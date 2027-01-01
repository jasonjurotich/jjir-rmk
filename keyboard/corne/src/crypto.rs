//! Key exchanges, random numbers and the pair secrets on flash.

use core::cell::RefCell;
use core::convert::Infallible;

use embassy_nrf::mode::Blocking;
use embassy_nrf::nvmc::Nvmc;
use embassy_nrf::rng::Rng;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex as Shared;
use embassy_sync::channel::Channel;
use embassy_sync::signal::Signal;
use rand_core::{TryCryptoRng, TryRng};
use seclink::session::{Bonds, Job, Platform, StorageError};
use seclink::store::Store;

/// The generator of the chip, with its bias correction on. If it ever repeats
/// itself it is broken, and the board restarts instead of making keys with it.
pub struct Random {
  chip: Rng<'static, Blocking>,
  last: u64,
}

impl Random {
  pub fn new(chip: Rng<'static, Blocking>) -> Self {
    chip.set_bias_correction(true);
    let mut random = Self { chip, last: 0 };
    random.draw();
    random
  }

  fn draw(&mut self) -> u64 {
    let new = self.chip.blocking_next_u64();
    assert!(new != self.last && new != 0 && new != u64::MAX);
    self.last = new;
    new
  }

  /// For the radio's timing and session numbers, not for keys.
  pub fn seed(&mut self) -> u32 {
    self.draw() as u32 | 1
  }
}

impl TryRng for Random {
  type Error = Infallible;
  fn try_next_u32(&mut self) -> Result<u32, Infallible> {
    Ok(self.draw() as u32)
  }
  fn try_next_u64(&mut self) -> Result<u64, Infallible> {
    Ok(self.draw())
  }
  fn try_fill_bytes(&mut self, out: &mut [u8]) -> Result<(), Infallible> {
    for part in out.chunks_mut(8) {
      part.copy_from_slice(&self.draw().to_le_bytes()[..part.len()]);
    }
    Ok(())
  }
}

impl TryCryptoRng for Random {}

static WORK: Channel<Shared, (usize, &'static mut Job), 2> = Channel::new();
static DONE: [Signal<Shared, &'static mut Job>; 2] =
  [const { Signal::new() }; 2];

/// Runs at the lowest priority: a key exchange takes 0.2 s, and radio, keys
/// and USB interrupt it.
pub async fn worker(mut random: Random) -> ! {
  loop {
    let (half, job) = WORK.receive().await;
    job.compute(&mut random);
    DONE[half].signal(job);
  }
}

pub type Secrets = RefCell<Store<Nvmc<'static>>>;

/// What a session needs. `slot`: which pair on the flash of this board.
pub struct Board<'a> {
  pub slot: usize,
  pub secrets: &'a Secrets,
}

impl Platform for Board<'_> {
  async fn compute(&mut self, job: &'static mut Job) -> &'static mut Job {
    WORK.send((self.slot, job)).await;
    DONE[self.slot].wait().await
  }
  fn bonds(&mut self) -> Result<Bonds, StorageError> {
    self.secrets.borrow().get(self.slot)
  }
  fn save(&mut self, bonds: &Bonds) -> bool {
    self.secrets.borrow_mut().set(self.slot, bonds)
  }
}
