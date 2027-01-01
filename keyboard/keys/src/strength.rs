//! The radio strength of the halves, chosen with three keys. The dongle keeps
//! the choice on its flash and tells each half on every new connection. The
//! dongle itself always sends as strongly as it can: it has no battery.

use core::sync::atomic::{AtomicU8, Ordering};

use embassy_futures::join::join;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Timer};
use rmk::event::{ActionEvent, EventSubscriber, SubscribableEvent};
use rmk::types::action::{Action, KeyAction};
use seclink::wire::Wire;

/// The numbers go to the halves and to the flash; 0 is what a half uses until
/// it is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Strength {
  /// The same as ZMK.
  Normal = 0,
  /// For quiet places.
  Low = 1,
  /// For crowded places.
  Strong = 2,
}

/// The first of three numbers that no MIDI key has (`midi::Key::code`).
const CODE: u8 = 83;
/// The halves hear of it before the flash is written: that stops the
/// processor for up to 0.1 s.
const BEFORE_SAVING: Duration = Duration::from_millis(1500);

impl Strength {
  pub const fn key(self) -> KeyAction {
    KeyAction::Single(Action::User(CODE + self as u8))
  }

  pub fn from_code(code: u8) -> Option<Self> {
    let all = [Self::Normal, Self::Low, Self::Strong];
    all.into_iter().find(|s| CODE + *s as u8 == code)
  }
}

pub struct Setting {
  wanted: Signal<CriticalSectionRawMutex, u8>,
  now: AtomicU8,
}

impl Default for Setting {
  fn default() -> Self {
    Self::new()
  }
}

impl Setting {
  pub const fn new() -> Self {
    Self {
      wanted: Signal::new(),
      now: AtomicU8::new(0),
    }
  }

  pub fn now(&self) -> u8 {
    self.now.load(Ordering::Relaxed)
  }

  pub fn set(&self, strength: u8) {
    self.wanted.signal(strength);
  }

  /// `saved`: the choice on the flash, which `save` changes.
  pub async fn run(
    &self,
    halves: [&Wire; 2],
    mut saved: u8,
    mut save: impl FnMut(u8),
  ) {
    let tell = |strength| {
      self.now.store(strength, Ordering::Relaxed);
      halves.iter().for_each(|half| half.tell(strength));
    };
    tell(saved);
    // Must never wait for anything else: RMK waits for it with every key.
    let keys = async {
      let mut actions = ActionEvent::subscriber();
      loop {
        let event = actions.next_event().await;
        if let Action::User(code) = event.action
          && event.keyboard_event.pressed
          && let Some(strength) = Strength::from_code(code)
        {
          self.set(strength as u8);
        }
      }
    };
    let follow = async {
      loop {
        tell(self.wanted.wait().await);
        Timer::after(BEFORE_SAVING).await;
        // Pressed again meanwhile: only the last one is saved.
        if !self.wanted.signaled() && self.now() != saved {
          saved = self.now();
          save(saved);
        }
      }
    };
    join(keys, follow).await;
  }
}
