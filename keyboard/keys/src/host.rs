//! Which system the computer runs, from what it asks over USB: for the keys of
//! its screenshots and for `place`. An iPhone asks the same as a Mac.

use core::sync::atomic::{AtomicU8, Ordering};

use crate::place::{self, News};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum System {
  Unknown = 0,
  /// Measured on a real one.
  Mac = 1,
  /// From what is written about them; not tried on a real one.
  Windows = 2,
  Linux = 3,
}

const DEVICE_TO_HOST: u8 = 0x80;
const GET_DESCRIPTOR: u8 = 6;
const CONFIGURATION: u8 = 2;
const NAME: u8 = 3;

/// The first question that tells it, or `None`.
pub fn told(setup: &[u8; 8]) -> Option<System> {
  let [DEVICE_TO_HOST, GET_DESCRIPTOR, _, kind, _, _, low, high] = *setup
  else {
    return None;
  };
  match (kind, u16::from_le_bytes([low, high])) {
    // Windows asks for 255 bytes before it knows the length, the others for 9.
    (CONFIGURATION, 255) => Some(System::Windows),
    // A name: Apple first asks how long it is.
    (NAME, 2) => Some(System::Mac),
    (NAME, 255) => Some(System::Linux),
    _ => None,
  }
}

static NOW: AtomicU8 = AtomicU8::new(System::Unknown as u8);

/// Only the first one counts: programs ask in their own way later.
pub fn setup(setup: &[u8; 8]) {
  if now() == System::Unknown
    && let Some(system) = told(setup)
  {
    NOW.store(system as u8, Ordering::Relaxed);
    if system != System::Mac {
      place::tell(News::System);
    }
  }
}

/// The computer starts again with its questions.
pub fn reset() {
  NOW.store(System::Unknown as u8, Ordering::Relaxed);
  place::tell(News::Reset);
}

pub fn now() -> System {
  let n = NOW.load(Ordering::Relaxed);
  let all = [System::Mac, System::Windows, System::Linux];
  let known = all.into_iter().find(|s| *s as u8 == n);
  known.unwrap_or(System::Unknown)
}
