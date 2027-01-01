//! How much of the stack was ever used. The size it needs can only be measured
//! on the board: the same code uses another amount on the Mac.

use core::ptr;

unsafe extern "C" {
  static _stack_start: u32;
  static _stack_end: u32;
}

const PAINT: u32 = 0x5AFE_57AC;
/// Left alone below the caller's stack pointer.
const MARGIN: usize = 256;

fn limits() -> (usize, usize) {
  (
    (&raw const _stack_end).addr(),
    (&raw const _stack_start).addr(),
  )
}

/// Call it first, before any interrupt runs.
#[inline(always)]
pub fn paint() {
  let (low, _) = limits();
  let top = cortex_m::register::msp::read() as usize - MARGIN;
  for at in (low..top).step_by(4) {
    // SAFETY: free stack below the frame that is running; the linker gives
    // its limits and no interrupt is enabled yet.
    unsafe { ptr::with_exposed_provenance_mut::<u32>(at).write_volatile(PAINT) }
  }
}

/// Bytes used at most until now, and the size.
pub fn used() -> (u32, u32) {
  let (low, high) = limits();
  let mut at = low;
  // SAFETY: aligned reads inside the stack.
  while at < high
    && unsafe { ptr::with_exposed_provenance::<u32>(at).read_volatile() }
      == PAINT
  {
    at += 4;
  }
  ((high - at) as u32, (high - low) as u32)
}
