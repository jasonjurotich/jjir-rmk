//! The middle priority: keys, sessions, USB. Key exchanges run below it.

use embassy_executor::{InterruptExecutor, SendSpawner};
use embassy_nrf::interrupt::{self, InterruptExt, Priority};

static MAIN: InterruptExecutor = InterruptExecutor::new();

#[embassy_nrf::pac::interrupt]
unsafe fn EGU1_SWI1() {
  // SAFETY: only from this handler, and `start` enabled it.
  unsafe { MAIN.on_interrupt() }
}

pub fn start() -> SendSpawner {
  interrupt::EGU1_SWI1.set_priority(Priority::P5);
  MAIN.start(interrupt::EGU1_SWI1)
}
