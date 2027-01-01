//! Packets waiting for the computer.
//!
//! The computer may stop reading at any time (asleep, program closed). Old
//! notes are then worthless and dropped, but a note that it already heard must
//! still end: the outbox remembers those and stops them first.

use crate::packet::Packet;
use crate::{NOTE_OFF, NOTE_ON};

const CAPACITY: usize = 128;
/// Packets in one USB transfer of 64 bytes.
const BATCH: usize = 16;
pub const TRANSFER: usize = 4 * BATCH;

pub struct Outbox {
  queue: [Packet; CAPACITY],
  start: usize,
  len: usize,
  /// The transfer that is being written.
  flying: [Packet; BATCH],
  flying_len: usize,
  /// One bit per note the computer may hear now.
  sounding: u128,
  /// Notes to stop before anything else.
  stop: u128,
}

impl Default for Outbox {
  fn default() -> Self {
    Self::new()
  }
}

impl Outbox {
  pub const fn new() -> Self {
    Self {
      queue: [[0; 4]; CAPACITY],
      start: 0,
      len: 0,
      flying: [[0; 4]; BATCH],
      flying_len: 0,
      sounding: 0,
      stop: 0,
    }
  }

  pub fn push(&mut self, packet: Packet) {
    if self.len == CAPACITY {
      self.drop_queue();
    }
    self.queue[(self.start + self.len) % CAPACITY] = packet;
    self.len += 1;
  }

  fn drop_queue(&mut self) {
    self.len = 0;
    self.stop = self.sounding;
  }

  /// The next transfer, or 0 bytes. Then call `sent` or `failed`.
  pub fn next(&mut self, out: &mut [u8; TRANSFER]) -> usize {
    self.flying_len = 0;
    while self.flying_len < BATCH {
      let packet = if self.stop != 0 {
        let note = self.stop.trailing_zeros() as u8;
        self.stop &= self.stop - 1;
        crate::packet::message([NOTE_OFF, note, 0])
      } else if self.len > 0 {
        let packet = self.queue[self.start];
        self.start = (self.start + 1) % CAPACITY;
        self.len -= 1;
        packet
      } else {
        break;
      };
      out[4 * self.flying_len..][..4].copy_from_slice(&packet);
      self.flying[self.flying_len] = packet;
      self.flying_len += 1;
    }
    4 * self.flying_len
  }

  pub fn sent(&mut self) {
    self.landed(true);
  }

  /// Nobody took it, or only perhaps: then its notes may sound, and they still
  /// have to be stopped.
  pub fn failed(&mut self) {
    self.landed(false);
    self.drop_queue();
  }

  fn landed(&mut self, surely: bool) {
    for packet in &self.flying[..self.flying_len] {
      let bit = 1u128 << (packet[2] & 0x7F);
      match packet[0] {
        9 if packet[1] & 0xF0 == NOTE_ON => self.sounding |= bit,
        8 if packet[1] & 0xF0 == NOTE_OFF && surely => self.sounding &= !bit,
        _ => {}
      }
    }
    self.flying_len = 0;
  }
}
