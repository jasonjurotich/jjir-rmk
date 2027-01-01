//! Test boards: how long the processor and the radio were on, which is what
//! empties a battery. The keyboard itself does not count.

use core::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use embassy_time::Instant;
use midi::sysex::Health;

const TEST: bool = cfg!(feature = "test-pair");

pub static SENDING: AtomicU32 = AtomicU32::new(0);
pub static RECEIVING: AtomicU32 = AtomicU32::new(0);
/// Frames that were to be sent, and that arrived.
pub static REQUESTS: AtomicU32 = AtomicU32::new(0);
pub static ANSWERS: AtomicU32 = AtomicU32::new(0);
/// What the half was told.
pub static STRENGTH: AtomicU8 = AtomicU8::new(0);

/// The cycle counter stands still while the processor sleeps.
pub fn start() {
  if TEST && let Some(mut p) = cortex_m::Peripherals::take() {
    p.DCB.enable_trace();
    p.DWT.enable_cycle_counter();
  }
}

pub fn one(what: &AtomicU32) {
  if TEST {
    what.fetch_add(1, Ordering::Relaxed);
  }
}

/// Adds the time until it is dropped, in ticks.
pub struct Count(&'static AtomicU32, Instant);

impl Count {
  pub fn new(what: &'static AtomicU32) -> Self {
    Self(what, Instant::now())
  }
}

impl Drop for Count {
  fn drop(&mut self) {
    if TEST {
      let ticks = self.1.elapsed().as_ticks() as u32;
      self.0.fetch_add(ticks, Ordering::Relaxed);
    }
  }
}

pub fn health() -> Health {
  let (stack_used, stack_size) = crate::stack::used();
  Health {
    stack_used,
    stack_size,
    woken: crate::remote::woken(),
    now: Instant::now().as_ticks() as u32,
    awake: cortex_m::peripheral::DWT::cycle_count() >> 11,
    sending: SENDING.load(Ordering::Relaxed),
    receiving: RECEIVING.load(Ordering::Relaxed),
    requests: REQUESTS.load(Ordering::Relaxed),
    answers: ANSWERS.load(Ordering::Relaxed),
    strength: STRENGTH.load(Ordering::Relaxed),
  }
}
