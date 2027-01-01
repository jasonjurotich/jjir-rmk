//! What a MIDI key on the keyboard does.

use crate::chord::{Chords, Type};
use crate::{
  NOTE_OFF, NOTE_ON, OCTAVE_DEFAULT, OCTAVE_MAX, TRANSPOSE_MAX, VELOCITY,
};

/// One MIDI key. RMK's keymap can only carry a number (`User(n)`), so each key
/// has one: `code` and `from_code` are exact opposites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
  /// Root of a chord, 0 = C up to 14 = E of the next octave.
  Root(u8),
  Type(Type),
  /// Stops every chord note.
  Panic,
  /// Semitones, -6..=6.
  Transpose(i8),
  /// Octave as QMK counts it, -2..=7.
  Octave(i8),
  /// MIDI note at the default octave, 36..=127.
  Note(u8),
}

const PANIC: u8 = 40;
const TRANSPOSE: u8 = 48;
const OCTAVE: u8 = 64;
const NOTE: u8 = 128;

impl Key {
  pub const fn code(self) -> u8 {
    match self {
      Key::Root(n) => {
        assert!(n < 15);
        n
      }
      Key::Type(kind) => 16 + kind as u8,
      Key::Panic => PANIC,
      Key::Transpose(n) => {
        assert!(n >= -TRANSPOSE_MAX && n <= TRANSPOSE_MAX);
        TRANSPOSE + (n + TRANSPOSE_MAX) as u8
      }
      Key::Octave(n) => {
        assert!(n >= -2 && n <= 7);
        OCTAVE + (n + 2) as u8
      }
      Key::Note(n) => {
        assert!(n < 128);
        NOTE + n
      }
    }
  }

  pub fn from_code(code: u8) -> Option<Self> {
    Some(match code {
      0..=14 => Key::Root(code),
      PANIC => Key::Panic,
      16..=32 => Key::Type(Type::ALL.get(usize::from(code - 16)).copied()?),
      TRANSPOSE..=60 => {
        Key::Transpose((code - TRANSPOSE) as i8 - TRANSPOSE_MAX)
      }
      OCTAVE..=73 => Key::Octave((code - OCTAVE) as i8 - 2),
      NOTE.. => Key::Note(code - NOTE),
      _ => return None,
    })
  }
}

/// All MIDI state of the keyboard. `send` gets complete 3-byte messages.
pub struct Midi {
  octave: u8,
  transpose: i8,
  /// The note each key really sent, so its Note Off matches even if octave or
  /// transpose changed meanwhile.
  sounding: [Option<u8>; 128],
  chords: Chords,
}

impl Default for Midi {
  fn default() -> Self {
    Self::new()
  }
}

impl Midi {
  pub const fn new() -> Self {
    Self {
      octave: OCTAVE_DEFAULT,
      transpose: 0,
      sounding: [None; 128],
      chords: Chords::new(),
    }
  }

  pub fn key(
    &mut self,
    key: Key,
    pressed: bool,
    now_ms: u32,
    send: &mut impl FnMut([u8; 3]),
  ) {
    if let Key::Note(tone) = key {
      return self.note(tone, pressed, send);
    }
    let mut chord_note = chord_sender(send);
    match key {
      Key::Root(root) if pressed => {
        self
          .chords
          .press(root, self.octave, self.transpose, &mut chord_note);
      }
      Key::Root(root) => self.chords.release(root, now_ms, &mut chord_note),
      Key::Type(kind) => self.chords.hold(kind, pressed),
      Key::Panic if pressed => self.chords.panic(&mut chord_note),
      Key::Transpose(n) if pressed => self.transpose = n,
      Key::Octave(n) if pressed => {
        self.octave = (n + 2).clamp(0, OCTAVE_MAX as i8) as u8;
      }
      Key::Panic | Key::Transpose(_) | Key::Octave(_) | Key::Note(_) => {}
    }
  }

  fn note(&mut self, tone: u8, on: bool, send: &mut impl FnMut([u8; 3])) {
    let slot = &mut self.sounding[usize::from(tone & 0x7F)];
    if on && slot.is_none() {
      let shift = 12 * (i16::from(self.octave) - i16::from(OCTAVE_DEFAULT));
      let note = i16::from(tone) + shift + i16::from(self.transpose);
      let note = (note & 0x7F) as u8;
      *slot = Some(note);
      send([NOTE_ON, note, VELOCITY]);
    } else if !on && let Some(note) = slot.take() {
      send([NOTE_OFF, note, VELOCITY]);
    }
  }

  /// Ends chords whose legato time is over.
  pub fn tick(&mut self, now_ms: u32, send: &mut impl FnMut([u8; 3])) {
    self.chords.tick(now_ms, &mut chord_sender(send));
  }

  /// Milliseconds until `tick` has something to do.
  pub fn next_tick(&self, now_ms: u32) -> Option<u32> {
    self.chords.next_tick(now_ms)
  }
}

fn chord_sender(send: &mut impl FnMut([u8; 3])) -> impl FnMut(bool, u8) {
  move |on, note| {
    send(if on {
      [NOTE_ON, note, VELOCITY]
    } else {
      [NOTE_OFF, note, 0]
    });
  }
}
