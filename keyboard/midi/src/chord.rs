//! Chord engine: hold a root, shape the chord with the type keys, change
//! chords without a gap.

const ROOTS: usize = 15;
/// Bass, root, 3rd, 5th, 6th, 7th, major 7th, 9th.
const MAX_NOTES: usize = 10;
/// How long the last chord rings on after its key, waiting for the next one.
pub const LEGATO_MS: u32 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Type {
  Min,
  Seventh,
  Maj7,
  Sus4,
  Sus2,
  Sixth,
  Add9,
  Dim,
  Aug,
  Bass,
  Bass3,
  Bass5,
  Flat5,
  Flat9,
  Bass7,
  Bass9,
  Bass4,
}

impl Type {
  pub const ALL: [Type; 17] = [
    Type::Min,
    Type::Seventh,
    Type::Maj7,
    Type::Sus4,
    Type::Sus2,
    Type::Sixth,
    Type::Add9,
    Type::Dim,
    Type::Aug,
    Type::Bass,
    Type::Bass3,
    Type::Bass5,
    Type::Flat5,
    Type::Flat9,
    Type::Bass7,
    Type::Bass9,
    Type::Bass4,
  ];
}

/// The notes one root key sent, so that its release stops exactly those.
#[derive(Clone, Copy)]
struct Held {
  notes: [u8; MAX_NOTES],
  count: usize,
}

impl Held {
  const NONE: Self = Self {
    notes: [0; MAX_NOTES],
    count: 0,
  };

  /// Ignores notes that do not exist in MIDI and repeated ones.
  fn add(&mut self, note: i16) {
    if let Ok(note) = u8::try_from(note)
      && note < 128
      && self.count < MAX_NOTES
      && !self.notes[..self.count].contains(&note)
    {
      self.notes[self.count] = note;
      self.count += 1;
    }
  }
}

pub struct Chords {
  /// One bit per held type key.
  types: u32,
  held: [Held; ROOTS],
  /// How many chords use each note: a shared one stops with the last of them.
  users: [u8; 128],
  /// One bit per root: key down / released but still ringing.
  down: u16,
  ringing: u16,
  released_at: [u32; ROOTS],
}

impl Default for Chords {
  fn default() -> Self {
    Self::new()
  }
}

impl Chords {
  pub const fn new() -> Self {
    Self {
      types: 0,
      held: [Held::NONE; ROOTS],
      users: [0; 128],
      down: 0,
      ringing: 0,
      released_at: [0; ROOTS],
    }
  }

  pub fn hold(&mut self, kind: Type, pressed: bool) {
    let bit = 1 << kind as u32;
    if pressed {
      self.types |= bit;
    } else {
      self.types &= !bit;
    }
  }

  fn has(&self, kind: Type) -> bool {
    self.types & (1 << kind as u32) != 0
  }

  /// The notes of the chord that the held type keys describe.
  fn notes(&self, root: u8, octave: u8, transpose: i8) -> Held {
    const PITCH: [i16; ROOTS] =
      [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16];
    let root =
      12 * i16::from(octave) + PITCH[usize::from(root)] + i16::from(transpose);
    let third = if self.has(Type::Sus4) {
      5
    } else if self.has(Type::Sus2) {
      2
    } else if self.has(Type::Min) || self.has(Type::Dim) {
      3
    } else {
      4
    };
    // FLAT5 keeps the major third: a dominant 7b5.
    let fifth = if self.has(Type::Flat5) {
      6
    } else if self.has(Type::Aug) {
      8
    } else if self.has(Type::Dim) {
      6
    } else {
      7
    };

    let mut held = Held::NONE;
    // One bass note, in this order of priority.
    if self.has(Type::Bass3) {
      held.add(root + third - 12);
    } else if self.has(Type::Bass5) {
      held.add(root + fifth - 12);
    } else if self.has(Type::Bass7) {
      held.add(root + if self.has(Type::Maj7) { 11 } else { 10 } - 12);
    } else if self.has(Type::Bass9) {
      held.add(root + 14 - 24);
    } else if self.has(Type::Bass4) {
      held.add(root + 5 - 12);
    } else if self.has(Type::Bass) {
      held.add(root - 12);
    }
    held.add(root);
    held.add(root + third);
    held.add(root + fifth);
    if self.has(Type::Sixth) {
      held.add(root + 9);
    }
    if self.has(Type::Seventh) {
      held.add(root + 10);
    }
    if self.has(Type::Maj7) {
      held.add(root + 11);
    }
    // FLAT9 replaces the ninth; with ADD9 it is a sharp ninth.
    if self.has(Type::Flat9) {
      held.add(root + if self.has(Type::Add9) { 15 } else { 13 });
    } else if self.has(Type::Add9) {
      held.add(root + 14);
    }
    held
  }

  pub fn press(
    &mut self,
    root: u8,
    octave: u8,
    transpose: i8,
    send: &mut impl FnMut(bool, u8),
  ) {
    let i = usize::from(root);
    // The same key again must not stack a second chord.
    self.stop(i, send);
    self.ringing &= !(1 << i);
    // New notes start before the old ones stop: no gap, and a note that both
    // chords share keeps sounding.
    let held = self.notes(root, octave, transpose);
    for note in &held.notes[..held.count] {
      let users = &mut self.users[usize::from(*note)];
      *users = users.saturating_add(1);
      send(true, *note);
    }
    self.held[i] = held;
    for other in 0..ROOTS {
      if self.ringing & (1 << other) != 0 {
        self.stop(other, send);
      }
    }
    self.ringing = 0;
    self.down |= 1 << i;
  }

  pub fn release(
    &mut self,
    root: u8,
    now_ms: u32,
    send: &mut impl FnMut(bool, u8),
  ) {
    let i = usize::from(root);
    self.down &= !(1 << i);
    if self.down != 0 {
      // Another chord sounds already; ringing on would smear them.
      self.stop(i, send);
    } else {
      self.ringing |= 1 << i;
      self.released_at[i] = now_ms;
    }
  }

  fn stop(&mut self, i: usize, send: &mut impl FnMut(bool, u8)) {
    let held = core::mem::replace(&mut self.held[i], Held::NONE);
    for note in &held.notes[..held.count] {
      let users = &mut self.users[usize::from(*note)];
      if *users == 0 {
        continue;
      }
      *users -= 1;
      if *users == 0 {
        send(false, *note);
      }
    }
  }

  pub fn panic(&mut self, send: &mut impl FnMut(bool, u8)) {
    for (note, users) in (0..).zip(&mut self.users) {
      if core::mem::take(users) > 0 {
        send(false, note);
      }
    }
    self.held = [Held::NONE; ROOTS];
    self.ringing = 0;
  }

  pub fn tick(&mut self, now_ms: u32, send: &mut impl FnMut(bool, u8)) {
    for i in 0..ROOTS {
      if self.ringing & (1 << i) != 0
        && now_ms.wrapping_sub(self.released_at[i]) >= LEGATO_MS
      {
        self.stop(i, send);
        self.ringing &= !(1 << i);
      }
    }
  }

  pub fn next_tick(&self, now_ms: u32) -> Option<u32> {
    (0..ROOTS)
      .filter(|i| self.ringing & (1 << i) != 0)
      .map(|i| {
        let elapsed = now_ms.wrapping_sub(self.released_at[i]);
        LEGATO_MS.saturating_sub(elapsed).max(1)
      })
      .min()
  }
}
