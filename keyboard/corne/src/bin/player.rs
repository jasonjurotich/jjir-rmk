//! A left half that plays by itself, for the spare boards.
#![no_std]
#![no_main]

use embassy_executor::Spawner;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
  corne::stack::paint();
  let p = corne::start_half();
  corne::half::start(corne::half::Kind::Player, p, spawner);
}
