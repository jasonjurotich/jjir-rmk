//! Two halves and a dongle that can be switched on and off, with a flash that
//! survives it.

use core::convert::Infallible;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use std::boxed::Box;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::vec::Vec;

use embassy_futures::join::{join, join3, join4};
use embassy_futures::select::select;
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::mutex::Mutex as AsyncMutex;
use embassy_time::{Duration, Instant, MockDriver, Timer};
use rand_core::{TryCryptoRng, TryRng};
use seclink::session::{
  self, Bonds, End, Job, Observer, Platform, StorageError,
};
use seclink::wire::Wire;

use super::air::{Air, Rng, SimRadio, new_air};
use crate::{Dongle, run_half};

pub const NET: u32 = 0x5445_5354;
const STEP: Duration = Duration::from_micros(50);
/// What a key exchange step takes on the nRF52840.
const COMPUTE: Duration = Duration::from_millis(250);

/// The simulated clock is one for the whole process.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub fn simulate<F: Future>(limit: Duration, scenario: F) -> F::Output {
  let _guard: MutexGuard<()> =
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
  MockDriver::get().reset();
  let mut cx = Context::from_waker(Waker::noop());
  let mut scenario = pin!(scenario);
  while Instant::now().as_ticks() < limit.as_ticks() {
    if let Poll::Ready(out) = scenario.as_mut().poll(&mut cx) {
      return out;
    }
    MockDriver::get().advance(STEP);
  }
  panic!("not finished after {} simulated ms", limit.as_millis());
}

pub struct TestCrypto(pub Rng);
impl TryRng for TestCrypto {
  type Error = Infallible;
  fn try_next_u32(&mut self) -> Result<u32, Infallible> {
    Ok(self.0.draw())
  }
  fn try_next_u64(&mut self) -> Result<u64, Infallible> {
    Ok(u64::from(self.0.draw()) << 32 | u64::from(self.0.draw()))
  }
  fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Infallible> {
    dst.iter_mut().for_each(|b| *b = self.0.draw() as u8);
    Ok(())
  }
}
impl TryCryptoRng for TestCrypto {}

/// Flash of one pairing.
#[derive(Default)]
pub struct Flash {
  pub bonds: Cell<Bonds>,
  pub broken: Cell<bool>,
  pub unreadable: Cell<bool>,
  /// The board loses power right after this many more saves.
  pub cut_after: Cell<Option<u32>>,
}

struct Board {
  flash: Rc<Flash>,
  power: Rc<Cell<bool>>,
  rng: TestCrypto,
  /// The dongle has one processor for both halves.
  processor: Rc<AsyncMutex<NoopRawMutex, ()>>,
}

impl Platform for Board {
  async fn compute(&mut self, job: &'static mut Job) -> &'static mut Job {
    let _busy = self.processor.lock().await;
    Timer::after(COMPUTE).await;
    job.compute(&mut self.rng);
    job
  }
  fn bonds(&mut self) -> Result<Bonds, StorageError> {
    if self.flash.unreadable.get() {
      return Err(StorageError);
    }
    Ok(self.flash.bonds.get())
  }
  fn save(&mut self, bonds: &Bonds) -> bool {
    if self.flash.broken.get() || !self.power.get() {
      return false;
    }
    self.flash.bonds.set(*bonds);
    if let Some(left) = self.flash.cut_after.get() {
      self.flash.cut_after.set(left.checked_sub(1));
      if left == 0 {
        self.power.set(false);
      }
    }
    true
  }
}

/// What came out on one side of one link, and what goes in.
#[derive(Default)]
pub struct End2 {
  pub received: RefCell<Vec<(Instant, u8)>>,
  pub to_send: RefCell<Vec<Vec<u8>>>,
  pub up: Cell<bool>,
  pub ups: Cell<u32>,
  pub ends: RefCell<Vec<End>>,
}

impl End2 {
  pub fn bytes(&self) -> Vec<u8> {
    self.received.borrow().iter().map(|(_, b)| *b).collect()
  }
  pub fn send(&self, data: &[u8]) {
    self.to_send.borrow_mut().push(data.to_vec());
  }
}

struct Ends<'a>(&'a End2);
impl Observer for Ends<'_> {
  fn ended(&self, why: End) {
    self.0.ends.borrow_mut().push(why);
  }
}

/// Runs instead of the simple test program on the dongle, for half `.0`.
pub type Runner =
  fn(usize, &'static Wire) -> core::pin::Pin<Box<dyn Future<Output = ()>>>;

pub struct World {
  pub dongle_runs: Option<Runner>,
  pub air: Rc<RefCell<Air>>,
  pub half_power: [Rc<Cell<bool>>; 2],
  pub dongle_power: Rc<Cell<bool>>,
  pub half_flash: [Rc<Flash>; 2],
  pub dongle_flash: [Rc<Flash>; 2],
  pub half_app: [End2; 2],
  pub dongle_app: [End2; 2],
  /// How long after power-on the dongle pairs.
  pub pairing: Cell<Duration>,
}

fn wire() -> &'static Wire {
  Box::leak(Box::new(Wire::new()))
}
fn job() -> &'static mut Job {
  Box::leak(Box::new(Job::new()))
}

async fn until(cell: &Cell<bool>, value: bool) {
  while cell.get() != value {
    Timer::after_millis(1).await;
  }
}

/// Runs `board()` anew each time the power comes on.
async fn powered<F: Future>(power: &Cell<bool>, board: impl Fn() -> F) {
  loop {
    until(power, true).await;
    select(board(), until(power, false)).await;
  }
}

/// Plays RMK: sends what the test wants, keeps what arrives.
async fn app(app: &Wire, end: &End2) {
  struct Off<'a>(&'a End2);
  impl Drop for Off<'_> {
    fn drop(&mut self) {
      self.0.up.set(false);
    }
  }
  let mut last = None;
  loop {
    let connection = app.next_connection(last).await;
    last = Some(connection.number());
    end.up.set(true);
    end.ups.set(end.ups.get() + 1);
    let _off = Off(end);
    let reads = async {
      let mut buf = [0; 64];
      while let Ok(n) = connection.read(&mut buf).await {
        let now = Instant::now();
        end
          .received
          .borrow_mut()
          .extend(buf[..n].iter().map(|b| (now, *b)));
      }
    };
    let writes = async {
      loop {
        let next = {
          let mut queue = end.to_send.borrow_mut();
          (!queue.is_empty()).then(|| queue.remove(0))
        };
        match next {
          Some(data) => {
            if connection.send(&data).await.is_err() {
              break;
            }
          }
          None => Timer::after_micros(100).await,
        }
      }
    };
    select(reads, writes).await;
  }
}

impl World {
  pub fn new(seed: u64, loss: u32) -> Self {
    Self {
      dongle_runs: None,
      air: new_air(seed, loss),
      half_power: Default::default(),
      dongle_power: Rc::default(),
      half_flash: Default::default(),
      dongle_flash: Default::default(),
      half_app: Default::default(),
      dongle_app: Default::default(),
      pairing: Cell::new(Duration::from_secs(120)),
    }
  }

  fn crypto(&self) -> TestCrypto {
    let mut air = self.air.borrow_mut();
    let seed = u64::from(air.rng.draw()) << 32 | u64::from(air.rng.draw());
    TestCrypto(Rng::seeded(seed))
  }

  async fn half(&self, i: usize) {
    let (radio, keyed) = (wire(), wire());
    let mut board = Board {
      flash: self.half_flash[i].clone(),
      power: self.half_power[i].clone(),
      rng: self.crypto(),
      processor: Rc::new(AsyncMutex::new(())),
    };
    let ends = Ends(&self.half_app[i]);
    let sim = SimRadio::new(&self.air, i);
    let until = Instant::now() + self.pairing.get();
    join3(
      run_half(sim, NET, i as u8, radio, keyed),
      session::run_half(i as u8, radio, keyed, &mut board, job(), until, &ends),
      app(keyed, &self.half_app[i]),
    )
    .await;
  }

  async fn dongle_half(
    &self,
    i: usize,
    radio: &'static Wire,
    processor: Rc<AsyncMutex<NoopRawMutex, ()>>,
  ) {
    let keyed = wire();
    let mut board = Board {
      flash: self.dongle_flash[i].clone(),
      power: self.dongle_power.clone(),
      rng: self.crypto(),
      processor,
    };
    let ends = Ends(&self.dongle_app[i]);
    let until = Instant::now() + self.pairing.get();
    join(
      session::run_dongle(
        i as u8,
        radio,
        keyed,
        &mut board,
        job(),
        until,
        &ends,
      ),
      async {
        match self.dongle_runs {
          Some(run) => run(i, keyed).await,
          None => app(keyed, &self.dongle_app[i]).await,
        }
      },
    )
    .await;
  }

  async fn dongle(&self) {
    let wires: [&Wire; 2] = [wire(), wire()];
    let radio = SimRadio::new(&self.air, 2);
    let processor = Rc::new(AsyncMutex::new(()));
    let dongle = Dongle {
      net: NET,
      wires,
      listener: (),
    };
    join3(
      dongle.run(radio),
      self.dongle_half(0, wires[0], processor.clone()),
      self.dongle_half(1, wires[1], processor),
    )
    .await;
  }

  /// Runs the three boards while `scenario` plays.
  pub async fn play<T>(&self, scenario: impl Future<Output = T>) -> T {
    let boards = join4(
      powered(&self.half_power[0], || self.half(0)),
      powered(&self.half_power[1], || self.half(1)),
      powered(&self.dongle_power, || self.dongle()),
      core::future::pending::<()>(),
    );
    match select(scenario, boards).await {
      embassy_futures::select::Either::First(out) => out,
      embassy_futures::select::Either::Second(_) => unreachable!(),
    }
  }

  pub fn all_on(&self) {
    self.dongle_power.set(true);
    self.half_power.iter().for_each(|p| p.set(true));
  }

  pub fn is_up(&self, i: usize) -> bool {
    let dongle = self.dongle_runs.is_some() || self.dongle_app[i].up.get();
    self.half_app[i].up.get() && dongle
  }

  /// Waits until half `i` is connected; returns how long it took.
  pub async fn connected(&self, i: usize) -> Duration {
    let start = Instant::now();
    while !self.is_up(i) {
      Timer::after_millis(1).await;
    }
    start.elapsed()
  }

  /// Both sides have the same confirmed secret for half `i`.
  pub fn paired(&self, i: usize) -> bool {
    let (half, dongle) = (
      self.half_flash[i].bonds.get(),
      self.dongle_flash[i].bonds.get(),
    );
    half.sure.is_some() && half.sure == dongle.sure
  }
}

impl World {
  /// The last frame half `i` sent, as an attacker recorded it.
  pub fn last_frame_of_half(&self, i: usize) -> Vec<u8> {
    let air = self.air.borrow();
    let mine = |f: &&Vec<u8>| f[6] == i as u8;
    air
      .log
      .iter()
      .rev()
      .find(mine)
      .expect("it sent something")
      .clone()
  }

  /// Sends a frame of an attacker on every channel.
  pub async fn inject(&self, frame: &[u8]) {
    use crate::Radio;
    let mut radio = SimRadio::new(&self.air, 9);
    for channel in 0..crate::CHANNELS {
      radio.tune(channel);
      radio.transmit(frame).await;
    }
  }
}
