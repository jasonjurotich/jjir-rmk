//! The right half.
#![no_std]
#![no_main]

use embassy_executor::Spawner;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
  corne::stack::paint();
  let p = corne::start_half();
  corne::half::start(corne::half::Kind::Right, p, spawner);
}
