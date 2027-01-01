//! Where the keyboard is, so that the left middle thumb opens the right grid.
//!
//! An iPhone or iPad cannot say what it is, and over USB it asks the same as a
//! Mac. So the others say it: a program on the Mac (`testpair`, `corne-here`),
//! and a remote desktop app on the iPad as long as it is in front, with the Mac on
//! its screen. Nobody says anything: an iPhone or iPad, and the thumb opens
//! the grid that was used last on one of them, also after the XIAO lost power.

use core::sync::atomic::{AtomicU8, Ordering};

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_time::{Duration, Instant};
pub use midi::sysex::Here;

use crate::grid::{Device, Key};
use crate::host::System;

/// What is heard about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
  Here(Here),
  /// The computer starts again with its questions: perhaps another one.
  Reset,
  /// `host` knows the system now.
  System,
}

/// That app and the Mac say it every 2 s.
const VALID: Duration = Duration::from_secs(5);

static NEWS: Channel<CriticalSectionRawMutex, News, 4> = Channel::new();
/// For the answer to a question.
static THUMB: AtomicU8 = AtomicU8::new(0);

/// Full: it is said again in 2 s.
pub fn tell(news: News) {
  let _ = NEWS.try_send(news);
}

pub async fn news() -> News {
  NEWS.receive().await
}

/// What the thumb opens: 0 nothing here (Ctrl+Cmd+Tab), else the number of the grid and 1.
pub fn thumb() -> u8 {
  THUMB.load(Ordering::Relaxed)
}

pub fn set_thumb(opens: Option<Device>) {
  let n = opens.map_or(0, |device| device as u8 + 1);
  THUMB.store(n, Ordering::Relaxed);
}

#[derive(Debug)]
pub struct Where {
  /// Of an iPhone or iPad, the last one used.
  touch: Device,
  mac: bool,
  /// After a reset: the Mac has to say it again until then.
  mac_until: Instant,
  /// The remote desktop app is in front until then.
  front_until: Option<Instant>,
  /// X or W on the mouse layer: the grid for any computer, or Ctrl+Cmd+Tab. Until
  /// the keyboard is somewhere else.
  chosen: Option<Option<Device>>,
}

impl Where {
  /// `touch`: from the flash.
  pub fn new(touch: Device) -> Self {
    Self {
      touch,
      mac: false,
      mac_until: Instant::MAX,
      front_until: None,
      chosen: None,
    }
  }

  /// For the flash.
  pub fn touch(&self) -> Device {
    self.touch
  }

  /// `None`: Ctrl+Cmd+Tab.
  pub fn opens(&self, system: System) -> Option<Device> {
    if self.front_until.is_some() {
      return None;
    }
    if let Some(chosen) = self.chosen {
      return chosen;
    }
    match system {
      _ if self.mac => None,
      System::Windows | System::Linux => Some(Device::Desk),
      System::Mac | System::Unknown => Some(self.touch),
    }
  }

  /// A key of the mouse layer.
  pub fn key(&mut self, key: Key) {
    match key {
      Key::Open(Device::Desk) => self.chosen = Some(Some(Device::Desk)),
      Key::Mac => self.chosen = Some(None),
      Key::Open(device) => {
        self.chosen = None;
        // On the Mac it is a mistake or a test.
        if !self.mac {
          self.touch = device;
        }
      }
      _ => {}
    }
  }

  pub fn hear(&mut self, news: News, now: Instant) {
    match news {
      News::Here(Here::Mac) => {
        self.moved(!self.mac);
        self.mac = true;
        self.mac_until = Instant::MAX;
      }
      News::Here(Here::Front) => {
        self.moved(self.front_until.is_none());
        self.front_until = Some(now + VALID);
      }
      News::Here(Here::Left) => {
        self.moved(self.front_until.is_some());
        self.front_until = None;
      }
      // A Mac that wakes up does this too.
      News::Reset if self.mac => self.mac_until = now + VALID,
      News::Reset | News::System => {}
    }
  }

  /// When to look again without news.
  pub fn until(&self) -> Instant {
    self.mac_until.min(self.front_until.unwrap_or(Instant::MAX))
  }

  pub fn look(&mut self, now: Instant) {
    if self.front_until.is_some_and(|until| until <= now) {
      self.hear(News::Here(Here::Left), now);
    }
    if self.mac_until <= now {
      self.moved(true);
      self.mac = false;
      self.mac_until = Instant::MAX;
    }
  }

  fn moved(&mut self, moved: bool) {
    if moved {
      self.chosen = None;
    }
  }
}
