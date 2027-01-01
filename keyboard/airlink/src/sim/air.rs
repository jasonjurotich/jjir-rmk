//! Simulated air: airtime, collisions, loss, forged and repeated frames.

use std::cell::RefCell;
use std::rc::Rc;
use std::vec::Vec;

use embassy_time::{Duration, Instant, Timer};

use crate::{MAX_FRAME, Radio};

/// Clear-channel check and ramp-up.
const SETUP: Duration = Duration::from_micros(300);
const BYTE: Duration = Duration::from_micros(32);
/// Preamble, start and length before the frame, checksum after it.
const EXTRA_BYTES: u32 = 8;

/// Deterministic: every failure can be replayed by its seed.
#[derive(Clone)]
pub struct Rng(pub u64);
impl Rng {
  pub fn seeded(seed: u64) -> Self {
    Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
  }
  pub fn draw(&mut self) -> u32 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    (self.0 >> 16) as u32
  }
  pub fn percent(&mut self, p: u32) -> bool {
    self.draw() % 100 < p
  }
}

struct Sending {
  id: u64,
  channel: usize,
  end: Instant,
  collided: bool,
}

struct Ear {
  radio: usize,
  channel: usize,
  since: Instant,
  heard: Option<Vec<u8>>,
}

pub struct Air {
  pub rng: Rng,
  /// Percent of frames lost, per channel.
  pub loss: [u32; crate::CHANNELS],
  /// A radio with a weak signal, and the percent of frames it loses both ways.
  pub weak: (usize, u32),
  /// Percent of frames with one byte changed and a valid checksum: only an
  /// attacker does that.
  pub forge: u32,
  /// Percent of frames after which an old one is sent again by an attacker.
  pub replay: u32,
  /// Every frame ever sent: what somebody listening has.
  pub log: Vec<Vec<u8>>,
  sending: Vec<Sending>,
  ears: Vec<Ear>,
  next_id: u64,
}

#[derive(Clone)]
pub struct SimRadio {
  air: Rc<RefCell<Air>>,
  id: usize,
  channel: usize,
}

pub fn new_air(seed: u64, loss: u32) -> Rc<RefCell<Air>> {
  Rc::new(RefCell::new(Air {
    rng: Rng::seeded(seed),
    loss: [loss; crate::CHANNELS],
    weak: (0, 0),
    forge: 0,
    replay: 0,
    log: Vec::new(),
    sending: Vec::new(),
    ears: Vec::new(),
    next_id: 0,
  }))
}

impl Air {
  fn hand_over(&mut self, from: usize, ch: usize, start: Instant, f: &[u8]) {
    let (weak, percent) = self.weak;
    for ear in &mut self.ears {
      let lost = (ear.radio == weak || from == weak)
        && percent > 0
        && self.rng.percent(percent);
      if !lost
        && ear.radio != from
        && ear.channel == ch
        && ear.since <= start
        && ear.heard.is_none()
      {
        ear.heard = Some(f.to_vec());
      }
    }
  }

  fn arrive(&mut self, from: usize, ch: usize, start: Instant, frame: &[u8]) {
    let (loss, forge, replay) = (self.loss[ch], self.forge, self.replay);
    if !self.rng.percent(loss) {
      let mut frame = frame.to_vec();
      if self.rng.percent(forge) {
        let at = self.rng.draw() as usize % frame.len();
        frame[at] ^= 1 << (self.rng.draw() % 8);
      }
      self.hand_over(from, ch, start, &frame);
    }
    if self.rng.percent(replay) {
      let old = self.rng.draw() as usize % self.log.len();
      let old = self.log[old].clone();
      // Reaches whoever starts listening next, and those who still are.
      self.hand_over(usize::MAX, ch, start, &old);
    }
  }
}

impl SimRadio {
  pub fn new(air: &Rc<RefCell<Air>>, id: usize) -> Self {
    Self {
      air: air.clone(),
      id,
      channel: 0,
    }
  }
}

/// Removes the ear when `receive` ends or is dropped.
struct Listening<'a>(&'a RefCell<Air>, usize);
impl Drop for Listening<'_> {
  fn drop(&mut self) {
    self.0.borrow_mut().ears.retain(|e| e.radio != self.1);
  }
}

impl Radio for SimRadio {
  async fn transmit(&mut self, frame: &[u8]) -> bool {
    let busy = |air: &Air, ch| {
      air
        .sending
        .iter()
        .any(|s| s.channel == ch && s.end > Instant::now())
    };
    if busy(&self.air.borrow(), self.channel) {
      Timer::after(SETUP).await;
      return false;
    }
    Timer::after(SETUP).await;
    let start = Instant::now();
    let end = start + BYTE * (frame.len() as u32 + EXTRA_BYTES);
    let id = {
      let mut air = self.air.borrow_mut();
      air.sending.retain(|s| s.end > start);
      let mut collided = false;
      for other in &mut air.sending {
        if other.channel == self.channel {
          other.collided = true;
          collided = true;
        }
      }
      air.next_id += 1;
      let id = air.next_id;
      air.sending.push(Sending {
        id,
        channel: self.channel,
        end,
        collided,
      });
      air.log.push(frame.to_vec());
      id
    };
    Timer::at(end).await;
    let mut air = self.air.borrow_mut();
    let at = air.sending.iter().position(|s| s.id == id);
    let collided = at.is_some_and(|at| air.sending.remove(at).collided);
    if !collided {
      air.arrive(self.id, self.channel, start, frame);
    }
    true
  }

  async fn receive(&mut self, frame: &mut [u8; MAX_FRAME]) -> usize {
    self.air.borrow_mut().ears.push(Ear {
      radio: self.id,
      channel: self.channel,
      since: Instant::now(),
      heard: None,
    });
    let _listening = Listening(&self.air, self.id);
    loop {
      let heard = {
        let mut air = self.air.borrow_mut();
        let ear = air.ears.iter_mut().find(|e| e.radio == self.id);
        ear.and_then(|e| e.heard.take())
      };
      if let Some(heard) = heard {
        frame[..heard.len()].copy_from_slice(&heard);
        return heard.len();
      }
      Timer::after_micros(50).await;
    }
  }

  fn strength(&self) -> u8 {
    50
  }
  fn tune(&mut self, channel: usize) {
    self.channel = channel;
  }
  fn rest(&mut self) {}
  fn random(&mut self) -> u32 {
    self.air.borrow_mut().rng.draw()
  }
}
