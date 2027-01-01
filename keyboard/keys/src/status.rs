//! What the dongle knows about the halves, for programs that ask over MIDI.

use core::cell::RefCell;

use critical_section::Mutex;
use embassy_time::Instant;
use midi::journal;
use midi::sysex::{Half, Reply};
use rmk::event::{EventSubscriber, PeripheralBatteryEvent, SubscribableEvent};
use rmk::types::battery::BatteryStatus;
use seclink::session::{End, Observer};

use crate::journal::Journal;

#[derive(Clone, Copy, Default)]
struct Record {
  half: Half,
  /// First radio contact since the keys last worked.
  contact: Option<Instant>,
}

pub struct Status {
  halves: Mutex<RefCell<[Record; 2]>>,
  journal: Mutex<RefCell<Journal>>,
}

impl Default for Status {
  fn default() -> Self {
    Self::new()
  }
}

impl Status {
  pub const fn new() -> Self {
    const NEW: Record = Record {
      half: Half {
        connected: false,
        level: None,
        connects: 0,
        reason: 0,
        changed_s: 0,
        strength: None,
        ready_ms: None,
      },
      contact: None,
    };
    Self {
      halves: Mutex::new(RefCell::new([NEW; 2])),
      journal: Mutex::new(RefCell::new(Journal::new())),
    }
  }

  fn with(&self, half: usize, f: impl FnOnce(&mut Record)) {
    critical_section::with(|cs| f(&mut self.halves.borrow_ref_mut(cs)[half]));
  }

  fn journal(&self, f: impl FnOnce(&mut Journal)) {
    critical_section::with(|cs| f(&mut self.journal.borrow_ref_mut(cs)));
  }

  /// Somebody pressed a key of this half.
  pub fn pressed(&self, half: usize) {
    self.journal(|j| j.pressed(half));
  }

  pub fn journal_page(&self, page: u8) -> Reply {
    critical_section::with(|cs| {
      let journal = self.journal.borrow_ref(cs);
      journal::page(page, now_s(), journal.entries())
    })
  }

  pub fn halves(&self) -> [Half; 2] {
    critical_section::with(|cs| self.halves.borrow_ref(cs).map(|r| r.half))
  }

  pub fn set_level(&self, half: usize, level: Option<u8>) {
    self.with(half, |r| r.half.level = level);
  }

  /// Keeps the battery levels that the halves report.
  pub async fn follow_batteries(&self) -> ! {
    let mut events = PeripheralBatteryEvent::subscriber();
    loop {
      let event = events.next_event().await;
      if event.id < 2
        && let BatteryStatus::Available { level, .. } = event.state.0
      {
        self.set_level(event.id, level);
      }
    }
  }
}

fn now_s() -> u32 {
  Instant::now().as_secs() as u32
}

impl airlink::Listener for &Status {
  fn heard(&self, half: usize, strength: u8) {
    self.with(half, |r| r.half.strength = Some(strength));
    self.journal(|j| j.heard(half, strength));
  }
  fn connected(&self, half: usize) {
    let mut first = false;
    self.with(half, |r| {
      first = r.contact.is_none();
      r.contact.get_or_insert_with(Instant::now);
    });
    if first {
      self.journal(|j| j.contact(half));
    }
  }
  fn disconnected(&self, half: usize) {
    self.journal(|j| j.lost(half));
  }
}

/// The status of one half, for its session.
pub struct OfHalf<'a>(pub &'a Status, pub usize);

impl Observer for OfHalf<'_> {
  fn keyed(&self) {
    let mut took = None;
    self.0.with(self.1, |r| {
      took = r.contact.take().map(|t| t.elapsed().as_millis() as u32);
      r.half.ready_ms = took;
      r.half.connected = true;
      r.half.connects = r.half.connects.saturating_add(1);
      r.half.changed_s = now_s();
    });
    self.0.journal(|j| j.keyed(self.1, took));
  }
  fn ended(&self, why: End) {
    self.0.with(self.1, |r| {
      if r.half.connected {
        r.half.changed_s = now_s();
      }
      r.half.connected = false;
      r.half.reason = why as u8;
    });
  }
}
