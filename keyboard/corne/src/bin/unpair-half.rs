//! Forgets the pair secrets of this board. Flash it on all three boards, then
//! their firmware again: they pair anew.
#![no_std]
#![no_main]

// For its vectors, panic and fault handlers.
use corne as _;

#[cortex_m_rt::entry]
fn main() -> ! {
  corne::board::unpair(embassy_nrf::init(corne::clocks()))
}
