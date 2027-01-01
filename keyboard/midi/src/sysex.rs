//! Battery and link state of the halves over MIDI, for programs on the
//! computer, same bytes as in zmk-pq-split.
//!
//! ```text
//! F0 7D 5A 01 F7  ->  F0 7D 5A 02 N {side connected level} F7
//! F0 7D 5A 03 F7  ->  F0 7D 5A 04 uptime(3) N {21 bytes per half} F7
//! F0 7D 5A 05 F7  ->  F0 7D 5A 06 stack used(3) stack size(3) woken counts(6 x 3)
//!                    radio strength F7
//! F0 7D 5A 07 F7  ->  the board waits for new firmware (test boards only)
//! F0 7D 5A 09 F7  ->  the test half turns itself off and starts again
//! F0 7D 5A 0B F7  ->  a picture of a part of the screen (test boards only)
//! F0 7D 5A 10+n F7 -> radio strength n for the half (test boards only)
//! F0 7D 5A 20+2p F7 -> page p of the `journal`
//! F0 7D 5A 34 n F7 -> where the keyboard is, `Here`; for n = 0 the answer
//!                    F0 7D 5A 35 what the left middle thumb opens F7
//! ```

use crate::journal;
use crate::packet::Packet;

pub const HALVES: usize = 2;
const LEVEL_UNKNOWN: u8 = 0x7F;
/// "Not reached" in the timings.
const NEVER: u32 = 0x1F_FFFF;
const PER_HALF: usize = 21;
pub const MAX_REPLY: usize = 9 + PER_HALF * HALVES;

const HERE: u8 = 0x34;

/// Said by a program there, every 2 s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Here {
  /// 1: this is the Mac.
  Mac,
  /// 2: a remote desktop app is in front on the iPad.
  Front,
  /// 3: it no longer is.
  Left,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
  Battery,
  Link,
  Stack,
  Flash,
  Nap,
  /// Stand still, to see the watchdog work.
  Freeze,
  /// Take a picture of an area, to see the exact mouse work.
  Picture,
  /// Radio strength of the halves.
  Strength(u8),
  /// A page of the `journal`.
  Journal(u8),
  Here(Here),
  /// What the left middle thumb opens.
  Thumb,
}

/// Puts the packets of a request together.
/// The longest request: `Here`.
const LONGEST: usize = 6;

pub struct Reader {
  bytes: [u8; LONGEST],
  len: usize,
}

impl Default for Reader {
  fn default() -> Self {
    Self {
      bytes: [0; LONGEST],
      len: 0,
    }
  }
}

impl Reader {
  pub fn packet(&mut self, packet: Packet) -> Option<Request> {
    let n = match packet[0] & 0x0F {
      4 | 7 => 3,
      6 => 2,
      5 => 1,
      _ => {
        self.len = 0;
        return None;
      }
    };
    if packet[1] == 0xF0 {
      self.len = 0;
    }
    for byte in &packet[1..=n] {
      if let Some(slot) = self.bytes.get_mut(self.len) {
        *slot = *byte;
      }
      // Counts on past the end, so a longer message never matches.
      self.len = self.len.saturating_add(1);
    }
    if packet[0] & 0x0F == 4 {
      return None;
    }
    let len = core::mem::take(&mut self.len);
    match *self.bytes.get(..len)? {
      [0xF0, 0x7D, 0x5A, 1, 0xF7] => Some(Request::Battery),
      [0xF0, 0x7D, 0x5A, 3, 0xF7] => Some(Request::Link),
      [0xF0, 0x7D, 0x5A, 5, 0xF7] => Some(Request::Stack),
      [0xF0, 0x7D, 0x5A, 7, 0xF7] => Some(Request::Flash),
      [0xF0, 0x7D, 0x5A, 9, 0xF7] => Some(Request::Nap),
      [0xF0, 0x7D, 0x5A, 11, 0xF7] => Some(Request::Picture),
      [0xF0, 0x7D, 0x5A, 13, 0xF7] => Some(Request::Freeze),
      [0xF0, 0x7D, 0x5A, n @ 16..32, 0xF7] => Some(Request::Strength(n - 16)),
      [0xF0, 0x7D, 0x5A, HERE, n, 0xF7] => match n {
        0 => Some(Request::Thumb),
        1 => Some(Request::Here(Here::Mac)),
        2 => Some(Request::Here(Here::Front)),
        3 => Some(Request::Here(Here::Left)),
        _ => None,
      },
      [0xF0, 0x7D, 0x5A, n, 0xF7] => {
        let n = n.checked_sub(journal::FIRST)?;
        let known = n % 2 == 0 && usize::from(n / 2) < journal::PAGES;
        known.then_some(Request::Journal(n / 2))
      }
      _ => None,
    }
  }
}

/// What the dongle knows about one half. Times are seconds since it started.
#[derive(Clone, Copy, Debug, Default)]
pub struct Half {
  /// Keys work.
  pub connected: bool,
  /// Percent.
  pub level: Option<u8>,
  pub connects: u8,
  /// Why the last session ended; `seclink::session::End` as a number.
  pub reason: u8,
  pub changed_s: u32,
  /// Signal in -dBm.
  pub strength: Option<u8>,
  /// Milliseconds from the first radio contact to working keys.
  pub ready_ms: Option<u32>,
}

/// A reply being written; it always fits in `MAX_REPLY`.
pub struct Reply {
  bytes: [u8; MAX_REPLY],
  len: usize,
}

impl Reply {
  pub(crate) fn new(kind: u8) -> Self {
    let mut reply = Self {
      bytes: [0; MAX_REPLY],
      len: 0,
    };
    reply.put(&[0xF0, 0x7D, 0x5A, kind]);
    reply
  }

  pub(crate) fn put(&mut self, bytes: &[u8]) {
    self.bytes[self.len..self.len + bytes.len()].copy_from_slice(bytes);
    self.len += bytes.len();
  }

  pub(crate) fn put21(&mut self, value: u32) {
    let v = value.min(NEVER);
    self.put(&[
      (v >> 14) as u8 & 0x7F,
      (v >> 7) as u8 & 0x7F,
      v as u8 & 0x7F,
    ]);
  }

  /// `None`, or too long for the field.
  pub(crate) fn put_time(&mut self, time: Option<u32>) {
    self.put21(time.unwrap_or(NEVER));
  }

  pub(crate) fn end(mut self) -> Self {
    self.put(&[0xF7]);
    self
  }

  pub fn as_bytes(&self) -> &[u8] {
    &self.bytes[..self.len]
  }
}

fn state(index: usize, half: &Half) -> [u8; 3] {
  let level = half.level.map_or(LEVEL_UNKNOWN, |l| l.min(100));
  // Side: 1 left, 2 right.
  [index as u8 + 1, u8::from(half.connected), level]
}

pub fn thumb(opens: u8) -> Reply {
  let mut reply = Reply::new(HERE + 1);
  reply.put(&[opens & 0x7F]);
  reply.end()
}

pub fn battery(halves: &[Half; HALVES]) -> Reply {
  let mut reply = Reply::new(2);
  reply.put(&[HALVES as u8]);
  for (i, half) in halves.iter().enumerate() {
    reply.put(&state(i, half));
  }
  reply.end()
}

pub fn link(halves: &[Half; HALVES], now_s: u32) -> Reply {
  let mut reply = Reply::new(4);
  reply.put21(now_s);
  reply.put(&[HALVES as u8]);
  for (i, half) in halves.iter().enumerate() {
    reply.put(&state(i, half));
    reply.put(&[half.connects.min(0x7F), half.reason & 0x7F]);
    reply.put21(now_s.saturating_sub(half.changed_s));
    // Bluetooth interval, latency and timeout: there are none.
    reply.put(&[0; 6]);
    reply.put(&[half.strength.unwrap_or(0x7F) & 0x7F]);
    reply.put21(if half.connected { 0 } else { NEVER });
    reply.put_time(half.ready_ms.filter(|_| half.connected));
  }
  reply.end()
}

/// How a board is doing. Times count up and start again at 2^21: `awake` (the
/// processor) in units of 32 us, the others in 1/32768 s.
#[derive(Clone, Copy, Debug, Default)]
pub struct Health {
  pub stack_used: u32,
  pub stack_size: u32,
  /// It started from its sleep.
  pub woken: bool,
  pub now: u32,
  pub awake: u32,
  pub sending: u32,
  pub receiving: u32,
  /// Frames.
  pub requests: u32,
  pub answers: u32,
  /// Of the radio: what this half was told, or the dongle tells.
  pub strength: u8,
}

pub fn health(health: &Health) -> Reply {
  let mut reply = Reply::new(6);
  reply.put21(health.stack_used);
  reply.put21(health.stack_size);
  reply.put(&[u8::from(health.woken)]);
  for count in [
    health.now,
    health.awake,
    health.sending,
    health.receiving,
    health.requests,
    health.answers,
  ] {
    reply.put21(count & NEVER);
  }
  reply.put(&[health.strength & 0x7F]);
  reply.end()
}
