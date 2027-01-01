use std::vec;
use std::vec::Vec;

use crate::chord::{LEGATO_MS, Type};
use crate::journal::{self, Entry};
use crate::sysex::{Half, Reader, Request};
use crate::{Key, Midi, packet, sysex};

const NOTHING: [[u8; 3]; 0] = [];

struct Player {
  midi: Midi,
  now: u32,
}

impl Player {
  fn new() -> Self {
    Self {
      midi: Midi::new(),
      now: 1000,
    }
  }
  fn key(&mut self, key: Key, pressed: bool) -> Vec<[u8; 3]> {
    let mut out = vec![];
    self.midi.key(key, pressed, self.now, &mut |m| out.push(m));
    out
  }
  fn wait(&mut self, ms: u32) -> Vec<[u8; 3]> {
    let mut out = vec![];
    self.now = self.now.wrapping_add(ms);
    self.midi.tick(self.now, &mut |m| out.push(m));
    out
  }
}

fn on(notes: &[u8]) -> Vec<[u8; 3]> {
  notes.iter().map(|n| [0x90, *n, 127]).collect()
}
fn off(notes: &[u8]) -> Vec<[u8; 3]> {
  notes.iter().map(|n| [0x80, *n, 0]).collect()
}

#[test]
fn every_key_has_its_own_number() {
  let mut seen = vec![];
  for code in 0..=255 {
    if let Some(key) = Key::from_code(code) {
      assert_eq!(key.code(), code);
      seen.push(code);
    }
  }
  assert_eq!(seen.len(), 15 + 17 + 1 + 13 + 10 + 128);
}

#[test]
fn a_note_stops_the_note_it_started() {
  let mut p = Player::new();
  assert_eq!(p.key(Key::Note(60), true), [[0x90, 60, 127]]);
  assert_eq!(p.key(Key::Octave(3), true), NOTHING);
  assert_eq!(p.key(Key::Transpose(-1), true), NOTHING);
  assert_eq!(p.key(Key::Note(60), true), NOTHING, "already sounding");
  assert_eq!(p.key(Key::Note(60), false), [[0x80, 60, 127]]);
  assert_eq!(p.key(Key::Note(60), true), [[0x90, 71, 127]]);
  assert_eq!(p.key(Key::Note(60), false), [[0x80, 71, 127]]);
  assert_eq!(p.key(Key::Note(60), false), NOTHING);
}

#[test]
fn chords_change_without_a_gap() {
  let mut p = Player::new();
  assert_eq!(p.key(Key::Root(0), true), on(&[48, 52, 55]));
  assert_eq!(p.key(Key::Root(0), false), NOTHING);
  p.key(Key::Type(Type::Min), true);
  p.wait(100);
  // E minor shares E and G with C major: only C stops.
  let mut want = on(&[52, 55, 59]);
  want.extend(off(&[48]));
  assert_eq!(p.key(Key::Root(4), true), want);
  p.key(Key::Root(4), false);
  assert_eq!(p.midi.next_tick(p.now), Some(LEGATO_MS));
  assert_eq!(p.wait(LEGATO_MS - 1), NOTHING);
  assert_eq!(p.wait(1), off(&[52, 55, 59]));
  assert_eq!(p.midi.next_tick(p.now), None);
}

#[test]
fn panic_stops_everything() {
  let mut p = Player::new();
  p.key(Key::Root(0), true);
  p.key(Key::Type(Type::Bass), true);
  p.key(Key::Root(7), true);
  assert_eq!(p.key(Key::Panic, true), off(&[43, 48, 52, 55, 59, 62]));
  assert_eq!(p.key(Key::Root(0), false), NOTHING);
}

#[test]
fn sysex_requests() {
  let read = |bytes: &[u8]| {
    let mut reader = Reader::default();
    packet::sysex(bytes).filter_map(|p| reader.packet(p)).last()
  };
  assert_eq!(read(&[0xF0, 0x7D, 0x5A, 1, 0xF7]), Some(Request::Battery));
  assert_eq!(read(&[0xF0, 0x7D, 0x5A, 3, 0xF7]), Some(Request::Link));
  assert_eq!(read(&[0xF0, 0x7D, 0x5A, 9, 0xF7]), Some(Request::Nap));
  assert_eq!(read(&[0xF0, 0x7D, 0x5A, 13, 0xF7]), Some(Request::Freeze));
  assert_eq!(read(&[0xF0, 0x7D, 0x5A, 11, 0xF7]), Some(Request::Picture));
  assert_eq!(read(&[0xF0, 0x7D, 0x5A, 1, 1, 0xF7]), None);
  assert_eq!(read(&[0xF0, 0x7D, 0x5A, 1, 0xF7, 0xF7]), None);
  // Any garbage must be harmless, and the next request still works.
  let mut reader = Reader::default();
  let mut x = 1u32;
  for _ in 0..100_000 {
    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    reader.packet(x.to_be_bytes());
  }
  let ask = [0xF0, 0x7D, 0x5A, 1, 0xF7];
  let got = packet::sysex(&ask).filter_map(|p| reader.packet(p)).last();
  assert_eq!(got, Some(Request::Battery));
}

#[test]
fn sysex_journal() {
  let read = |byte: u8| {
    let mut reader = Reader::default();
    let ask = [0xF0, 0x7D, 0x5A, byte, 0xF7];
    packet::sysex(&ask).filter_map(|p| reader.packet(p)).last()
  };
  assert_eq!(read(0x20), Some(Request::Journal(0)));
  assert_eq!(read(0x2E), Some(Request::Journal(7)));
  assert_eq!((read(0x21), read(0x31), read(0x7E)), (None, None, None));
  let entry = |n: u8| Entry {
    half: n % 2,
    at_s: 1000,
    silent_ms: Some(u32::MAX),
    ready_ms: Some(300),
    first_key_ms: None,
    strength: Some(70 + n),
  };
  let reply = journal::page(0, 1200, (0..4).map(entry));
  let bytes = reply.as_bytes();
  assert_eq!(bytes.len(), 9 + 3 * 14);
  assert_eq!(&bytes[3..8], [0x21, 0, 9, 48, 3]);
  let max = [0x7F; 3];
  assert_eq!(&bytes[8..12], [1, 0, 7, 104]);
  assert_eq!((&bytes[12..15], &bytes[18..21]), (&max[..], &max[..]));
  assert_eq!(&bytes[15..18], [0, 2, 44]);
  assert_eq!((bytes[21], bytes[22], bytes[35]), (70, 2, 71));
  assert!(bytes[1..bytes.len() - 1].iter().all(|b| *b < 0x80));
  let reply = journal::page(1, 1200, (0..4).map(entry));
  assert_eq!(reply.as_bytes()[7..9], [1, 2]);
  assert_eq!(reply.as_bytes().len(), 9 + 14);
}

#[test]
fn sysex_replies_have_the_old_shape() {
  let halves = [
    Half {
      connected: true,
      level: Some(87),
      connects: 3,
      reason: 1,
      changed_s: 1000,
      strength: Some(61),
      ready_ms: Some(700),
    },
    Half::default(),
  ];
  assert_eq!(
    sysex::battery(&halves).as_bytes(),
    [0xF0, 0x7D, 0x5A, 2, 2, 1, 1, 87, 2, 0, 0x7F, 0xF7]
  );
  let reply = sysex::link(&halves, 1200);
  let bytes = reply.as_bytes();
  assert_eq!(bytes.len(), 9 + 2 * 21);
  assert_eq!(&bytes[4..8], [0, 9, 48, 2]);
  assert_eq!(&bytes[8..16], [1, 1, 87, 3, 1, 0, 1, 72]);
  assert_eq!(&bytes[22..29], [61, 0, 0, 0, 0, 5, 60]);
  assert!(bytes[1..bytes.len() - 1].iter().all(|b| *b < 0x80));
}

/// Prints what random playing sends, to compare with the C engine:
/// `cargo test --release trace -- --ignored --nocapture`.
#[test]
#[ignore = "only for the comparison with the C original"]
fn trace() {
  // The C enum: 0..=14 roots, 15..=26 types, 27 panic, 28..=32 types.
  let mut x = 0x1234_5678u32;
  let mut next = || {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x
  };
  let mut p = Player::new();
  let mut sum = 0xCBF2_9CE4_8422_2325u64;
  let mut count = 0u64;
  for n in 0..5_000_000u32 {
    let what = next() % 40;
    let pressed = next() % 2 == 0;
    let wait = if next() % 3 == 0 {
      next() % 400
    } else {
      next() % 20
    };
    let mut out = p.wait(wait);
    let key = match what {
      0..=14 => Key::Root(what as u8),
      15..=26 => Key::Type(Type::ALL[what as usize - 15]),
      27 => Key::Panic,
      28..=32 => Key::Type(Type::ALL[what as usize - 16]),
      33..=35 => Key::Octave((next() % 10) as i8 - 2),
      _ => Key::Transpose((next() % 13) as i8 - 6),
    };
    let is_state = matches!(key, Key::Octave(_) | Key::Transpose(_));
    out.extend(p.key(key, pressed || is_state));
    let due = p.midi.next_tick(p.now).map_or(-1, |v| v as i64);
    for m in &out {
      for b in [m[0], m[1]] {
        sum = (sum ^ u64::from(b)).wrapping_mul(0x100_0000_01B3);
      }
      count += 1;
    }
    sum = (sum ^ (due as u64 & 0xFFFF)).wrapping_mul(0x100_0000_01B3);
    if n < 200 || n % 100_000 == 0 {
      std::println!("T {n} {count} {sum:016x} {due}");
    }
  }
  std::println!("T end {count} {sum:016x}");
}

/// A computer that stops reading at random moments, and sometimes got a
/// transfer that looked lost. In the end nothing may sound that is not played.
#[test]
fn no_note_hangs_when_the_computer_stops_reading() {
  use crate::outbox::{Outbox, TRANSFER};
  let mut x = 7u32;
  let mut draw = |n: u32| {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x % n
  };
  for _ in 0..300 {
    let mut outbox = Outbox::new();
    let mut heard = [false; 128];
    let mut played = [false; 128];
    let mut buf = [0; TRANSFER];
    let mut hear = |bytes: &[u8]| {
      for p in bytes.chunks(4) {
        heard[p[2] as usize] = p[1] == 0x90;
      }
    };
    for _ in 0..2000 {
      let note = draw(128) as usize;
      played[note] = !played[note];
      let status = if played[note] { 0x90 } else { 0x80 };
      outbox.push(packet::message([status, note as u8, 127]));
      if draw(20) == 0 {
        let n = outbox.next(&mut buf);
        match draw(4) {
          0 => outbox.failed(),
          1 => {
            hear(&buf[..n]);
            outbox.failed();
          }
          _ => {
            hear(&buf[..n]);
            outbox.sent();
          }
        }
      }
    }
    for note in (0..128).filter(|n| played[*n]) {
      outbox.push(packet::message([0x80, note as u8, 0]));
    }
    loop {
      let n = outbox.next(&mut buf);
      if n == 0 {
        break;
      }
      hear(&buf[..n]);
      outbox.sent();
    }
    assert!(heard.iter().all(|h| !h));
  }
}
