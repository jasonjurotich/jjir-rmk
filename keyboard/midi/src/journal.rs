//! The journal of the last connections, for finding out about short losses and
//! about the key that wakes a half. It never says which key it was.
//!
//! ```text
//! F0 7D 5A 20+2p F7 -> F0 7D 5A 21+2p uptime(3) N {14 bytes each} F7
//! each: side at_s(3) silent_ms(3) ready_ms(3) first_key_ms(3) strength
//! ```
//! Page 0 has the newest three, the newest first.

use crate::sysex::Reply;

pub const PER_PAGE: usize = 3;
pub const PAGES: usize = 8;
pub const ENTRIES: usize = PER_PAGE * PAGES;
/// The first request; its answers have the odd numbers in between.
pub const FIRST: u8 = 0x20;

/// One time that the keys of a half began to work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
  pub half: u8,
  /// Seconds after the start of the dongle.
  pub at_s: u32,
  /// How long nothing was heard before. `None`: never heard until then.
  pub silent_ms: Option<u32>,
  /// From the first radio contact to working keys.
  pub ready_ms: Option<u32>,
  /// From then to the first key press.
  pub first_key_ms: Option<u32>,
  /// Signal just before the silence, in -dBm.
  pub strength: Option<u8>,
}

/// `entries`: the newest first.
pub fn page(
  page: u8,
  now_s: u32,
  entries: impl Iterator<Item = Entry> + Clone,
) -> Reply {
  let mut reply = Reply::new(FIRST + 2 * page + 1);
  let entries = entries.skip(usize::from(page) * PER_PAGE).take(PER_PAGE);
  reply.put21(now_s);
  reply.put(&[entries.clone().count() as u8]);
  for entry in entries {
    reply.put(&[entry.half + 1]);
    reply.put21(entry.at_s);
    for time in [entry.silent_ms, entry.ready_ms, entry.first_key_ms] {
      reply.put_time(time);
    }
    reply.put(&[entry.strength.unwrap_or(0x7F) & 0x7F]);
  }
  reply.end()
}
