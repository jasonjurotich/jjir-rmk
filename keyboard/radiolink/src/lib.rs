//! Reliable, ordered byte stream between each keyboard half and the USB dongle.
//!
//! Pure protocol, no hardware: the caller sends and receives the frames and
//! supplies time and randomness, so everything here is tested on the Mac.
//!
//! The dongle has USB power and always listens. A half starts every exchange
//! (one request, one reply) and its radio is off in between, which is what
//! saves its battery. Data for a half travels in the reply.
//!
//! Each direction is stop-and-wait: one unacknowledged frame, numbered with a
//! `u8`. `ack` is always the next number the sender of the frame expects.
//!
//! NOT encrypted. A frame can be forged, so nothing here is trusted: pqlink
//! must run on top of the stream before this carries real keys.
#![no_std]

#[cfg(test)]
extern crate std;

mod dongle;
mod frame;
mod half;
#[cfg(test)]
mod tests;

pub use dongle::DonglePeer;
pub use frame::{Frame, HEADER_LEN, Kind, MAX_FRAME, MAX_PAYLOAD};
pub use half::Half;

/// What a received frame means for the byte stream above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event<'a> {
  /// Nothing for the stream.
  None,
  /// A new session: both directions start empty, drop half-read messages.
  Reset,
  /// The next bytes of the stream.
  Data(&'a [u8]),
}

/// One direction's sender: the frame that is waiting for its ack.
struct Outbox {
  seq: u8,
  len: usize,
  buf: [u8; MAX_PAYLOAD],
}

impl Outbox {
  const fn new() -> Self {
    Self {
      seq: 0,
      len: 0,
      buf: [0; MAX_PAYLOAD],
    }
  }

  fn is_empty(&self) -> bool {
    self.len == 0
  }

  /// Takes up to one frame of bytes; returns how many. 0 while one is waiting.
  fn load(&mut self, data: &[u8]) -> usize {
    if !self.is_empty() {
      return 0;
    }
    let n = data.len().min(MAX_PAYLOAD);
    self.buf[..n].copy_from_slice(&data[..n]);
    self.len = n;
    n
  }

  fn acked(&mut self, ack: u8) {
    if !self.is_empty() && ack == self.seq.wrapping_add(1) {
      self.len = 0;
      self.seq = ack;
    }
  }

  fn payload(&self) -> &[u8] {
    &self.buf[..self.len]
  }
}

/// Accepts `frame`'s payload if it is the next one and fits in `room` bytes.
fn accept<'a>(expected: &mut u8, frame: &Frame<'a>, room: usize) -> Event<'a> {
  let n = frame.payload.len();
  if n == 0 || frame.seq != *expected || n > room {
    return Event::None;
  }
  *expected = expected.wrapping_add(1);
  Event::Data(frame.payload)
}
