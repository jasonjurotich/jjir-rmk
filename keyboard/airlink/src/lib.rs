//! What a half and the dongle do with their radios. Generic over the radio, so
//! the tests run exactly this code on simulated air.
#![no_std]
#![allow(async_fn_in_trait)]

#[cfg(any(test, feature = "sim"))]
extern crate std;

mod dongle;
mod half;
#[cfg(any(test, feature = "sim"))]
pub mod sim;
#[cfg(test)]
mod tests;

pub use dongle::{Dongle, Listener};
pub use half::run_half;
pub use radiolink::MAX_FRAME;

/// The four channels that lie between the Wi-Fi channels 1, 6 and 11.
pub const CHANNELS: usize = 4;

pub trait Radio {
  /// Sends one frame. False if the channel was busy and it was not sent.
  async fn transmit(&mut self, frame: &[u8]) -> bool;
  /// Waits for one intact frame. Can be dropped while it waits.
  async fn receive(&mut self, frame: &mut [u8; MAX_FRAME]) -> usize;
  /// Whether the `receive` that waits now is hearing a frame already. True if
  /// the radio cannot tell.
  fn arriving() -> bool {
    true
  }
  /// Signal of the last received frame, in -dBm.
  fn strength(&self) -> u8;
  /// Index into the channel list, below `CHANNELS`.
  fn tune(&mut self, channel: usize);
  /// Half: how strongly to send from now on. `level`: what the dongle told,
  /// `again`: the last frame was lost.
  fn set_strength(&mut self, _level: u8, _again: bool) {}
  /// Lowest power until the next transmit or receive.
  fn rest(&mut self);
  fn random(&mut self) -> u32;
}
