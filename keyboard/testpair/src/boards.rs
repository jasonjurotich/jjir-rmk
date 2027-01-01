//! The two spare boards, and the boards that must never be touched.

use std::fs;
use std::path::{Path, PathBuf};

use crate::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
  Xiao,
  Half,
}

impl Role {
  pub const ALL: [Self; 2] = [Self::Xiao, Self::Half];

  pub fn word(self) -> &'static str {
    match self {
      Self::Xiao => "xiao",
      Self::Half => "half",
    }
  }
  /// Its name on USB with our firmware.
  pub fn name(self) -> &'static str {
    match self {
      Self::Xiao => "Corne TEST",
      Self::Half => "Corne TEST half",
    }
  }
  pub fn port(self) -> &'static str {
    match self {
      Self::Xiao => "Corne TEST MIDI",
      Self::Half => "Corne TEST half MIDI",
    }
  }
  pub fn file(self) -> PathBuf {
    let name = match self {
      Self::Xiao => "test-dongle.uf2",
      Self::Half => "test-half-that-plays.uf2",
    };
    here().join("../flash").join(name)
  }
  /// Erases the secret of the pair.
  pub fn unpair_file(self) -> PathBuf {
    let name = match self {
      Self::Xiao => "unpair-dongle.uf2",
      Self::Half => "unpair-half.uf2",
    };
    here().join("../flash").join(name)
  }
  /// From the `INFO_UF2.TXT` of the bootloader's drive.
  pub fn of_drive(info: &str) -> Option<Self> {
    let info = info.to_lowercase();
    let is = |words: &[&str]| words.iter().any(|w| info.contains(w));
    match (
      is(&["xiao", "seeed"]),
      is(&["nice!nano", "nicenano", "nice nano"]),
    ) {
      (true, false) => Some(Self::Xiao),
      (false, true) => Some(Self::Half),
      _ => None,
    }
  }
}

fn here() -> &'static Path {
  Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn list() -> PathBuf {
  here().join("boards.txt")
}

/// One of the keyboard in daily use: its serial number is a line of `never.txt`.
pub fn is_daily(serial: &str) -> bool {
  let never = fs::read_to_string(here().join("never.txt")).unwrap_or_default();
  is_in(&never, serial)
}

fn is_in(never: &str, serial: &str) -> bool {
  let mut lines = never.lines();
  lines.any(|line| line.trim().eq_ignore_ascii_case(serial))
}

/// The serial number of a spare board, once `add` has written it down.
pub fn serial(role: Role) -> Option<String> {
  let text = fs::read_to_string(list()).ok()?;
  let words = text.lines().filter_map(|l| l.split_once(' '));
  let mut mine = words.filter(|(word, _)| *word == role.word());
  let serial = mine.next()?.1.trim().to_string();
  (!is_daily(&serial)).then_some(serial)
}

pub fn write_down(role: Role, serial: &str) -> Result<()> {
  if is_daily(serial) {
    return Err("this board belongs to the keyboard in daily use".into());
  }
  let mut text = String::new();
  for r in Role::ALL {
    let known = if r == role {
      Some(serial.to_string())
    } else {
      self::serial(r)
    };
    if let Some(known) = known {
      text += &format!("{} {known}\n", r.word());
    }
  }
  Ok(fs::write(list(), text)?)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn knows_the_boards() {
    let xiao = "UF2 Bootloader 0.6.1\nModel: Seeed XIAO nRF52840\n\
                Board-ID: nRF52840-SeeedXiao-v1";
    let nano = "UF2 Bootloader 0.6.0\nModel: nice!nano\n\
                Board-ID: nRF52840-nicenano";
    assert_eq!(Role::of_drive(xiao), Some(Role::Xiao));
    assert_eq!(Role::of_drive(nano), Some(Role::Half));
    assert_eq!(Role::of_drive("Model: Raspberry Pi RP2"), None);
  }

  #[test]
  fn never_the_daily_keyboard() {
    let never = "0123456789ABCDEF\n  FEDCBA9876543210 \n";
    assert!(is_in(never, "0123456789abcdef"));
    assert!(is_in(never, "FEDCBA9876543210"));
    assert!(!is_in(never, "0123456789ABCDE0"));
  }
}
