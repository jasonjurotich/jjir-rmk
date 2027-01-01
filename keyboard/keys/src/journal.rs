//! Remembers how the last connections of the halves went.

use embassy_time::Instant;
use midi::journal::{ENTRIES, Entry};

#[derive(Clone, Copy)]
struct Contact {
  at: Instant,
  strength: u8,
}

/// What is known of a half between two connections.
#[derive(Clone, Copy)]
struct Now {
  /// The last frame from it.
  heard: Option<Contact>,
  /// The one before.
  before: Option<Contact>,
  /// The last one before the radio link was given up.
  lost: Option<Contact>,
  silent_ms: Option<u32>,
  /// Working keys that nobody has pressed yet: since when, and which entry.
  unused: Option<(Instant, usize)>,
}

pub struct Journal {
  halves: [Now; 2],
  entries: [Option<Entry>; ENTRIES],
  /// The place of the next entry.
  next: usize,
}

fn ms(from: Instant, to: Instant) -> u32 {
  let ms = to.saturating_duration_since(from).as_millis();
  u32::try_from(ms).unwrap_or(u32::MAX)
}

impl Default for Journal {
  fn default() -> Self {
    Self::new()
  }
}

impl Journal {
  pub const fn new() -> Self {
    const NEW: Now = Now {
      heard: None,
      before: None,
      lost: None,
      silent_ms: None,
      unused: None,
    };
    Self {
      halves: [NEW; 2],
      entries: [None; ENTRIES],
      next: 0,
    }
  }

  pub fn heard(&mut self, half: usize, strength: u8) {
    let now = &mut self.halves[half];
    now.before = now.heard;
    now.heard = Some(Contact {
      at: Instant::now(),
      strength,
    });
  }

  /// The radio link is gone.
  pub fn lost(&mut self, half: usize) {
    let now = &mut self.halves[half];
    now.lost = now.lost.or(now.heard);
    now.unused = None;
  }

  /// The first radio contact after that; `heard` knows of it already.
  pub fn contact(&mut self, half: usize) {
    let now = &mut self.halves[half];
    now.lost = now.lost.or(now.before);
    now.silent_ms = now.lost.map(|c| ms(c.at, Instant::now()));
  }

  /// Its keys work.
  pub fn keyed(&mut self, half: usize, ready_ms: Option<u32>) {
    let now = &mut self.halves[half];
    let at = Instant::now();
    let entry = Entry {
      half: half as u8,
      at_s: at.as_secs() as u32,
      silent_ms: now.silent_ms.take(),
      ready_ms,
      first_key_ms: None,
      strength: now.lost.take().map(|c| c.strength),
    };
    now.unused = Some((at, self.next));
    self.entries[self.next] = Some(entry);
    self.next = (self.next + 1) % ENTRIES;
  }

  pub fn pressed(&mut self, half: usize) {
    if let Some((since, i)) = self.halves[half].unused.take()
      && let Some(entry) = &mut self.entries[i]
      && usize::from(entry.half) == half
    {
      entry.first_key_ms = Some(ms(since, Instant::now()));
    }
  }

  /// The newest first.
  pub fn entries(&self) -> impl Iterator<Item = Entry> + Clone {
    let (new, old) = self.entries.split_at(self.next);
    new.iter().rev().chain(old.iter().rev()).flatten().copied()
  }
}
