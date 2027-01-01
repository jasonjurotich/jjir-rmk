//! The USB dongle.
#![no_std]
#![no_main]

use embassy_executor::Spawner;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
  corne::stack::paint();
  let p = embassy_nrf::init(corne::clocks());
  corne::dongle::start(p, spawner);
}
