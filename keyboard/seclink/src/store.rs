//! The pair secrets on flash, safe against losing power at any moment.
//!
//! Two pages take turns: a new record goes to the page that does not hold the
//! current one, so a complete record exists all the time. The dongle keeps the
//! secrets of both halves, a half only its own.
//!
//! Once the new record is complete the old one is marked as replaced. So if
//! the newest record is ever lost, the store reports an error; the older one
//! could say "not paired yet", which would let a stranger pair.

use embedded_storage::nor_flash::{NorFlash, ReadNorFlash};
use sha2::{Digest, Sha384};
use zeroize::Zeroize;

use crate::crypto::{BOND_LEN, Bond};
use crate::session::{Bonds, StorageError};

pub const HALVES: usize = 2;
pub const PAGE: u32 = 4096;
/// Flash space needed at `start`.
pub const SIZE: u32 = 2 * PAGE;

const MAGIC: [u8; 4] = *b"SLK1";
const SLOT: usize = 4 + BOND_LEN;
const BODY: usize = 8 + HALVES * 2 * SLOT;
/// A byte of the first slot that was always 0 before it had a use.
const SETTING: usize = 9;
const CHECK: usize = 16;
/// Written last; still blank means that the record was cut short.
const DONE: usize = 4;
/// Blank until a newer record is complete.
const REPLACED: usize = 4;
const RECORD: usize = BODY + CHECK + DONE + REPLACED;

pub struct Store<F> {
  flash: F,
  start: u32,
  bonds: [Bonds; HALVES],
  setting: u8,
  number: u32,
  /// The page with the current record.
  current: Option<u32>,
  readable: bool,
}

enum Page {
  Blank,
  /// Cut short, so it never counted.
  Torn,
  /// Cut short while it was erased, or damaged later.
  Damaged,
  Good {
    number: u32,
    bonds: [Bonds; HALVES],
    setting: u8,
    replaced: bool,
  },
}

impl<F: NorFlash + ReadNorFlash> Store<F> {
  /// `start`: address of `SIZE` bytes that nothing else uses.
  pub fn open(flash: F, start: u32) -> Self {
    let mut store = Self {
      flash,
      start,
      bonds: Default::default(),
      setting: 0,
      number: 0,
      current: None,
      readable: false,
    };
    let (Some(a), Some(b)) = (store.read(0), store.read(1)) else {
      return store;
    };
    let blank = |page: &Page| matches!(page, Page::Blank | Page::Torn);
    let nothing = blank(&a) && blank(&b);
    let good = |at: u32, page: Page| match page {
      Page::Good {
        number,
        bonds,
        setting,
        replaced,
      } => Some((at, number, bonds, setting, replaced)),
      _ => None,
    };
    let (newest, older) = match (good(0, a), good(1, b)) {
      // Neighbours, also when the number wraps.
      (Some(a), Some(b)) if a.1.wrapping_sub(b.1) == 1 => (a, Some(b)),
      (Some(a), Some(b)) => (b, Some(a)),
      (Some(one), None) | (None, Some(one)) => (one, None),
      (None, None) => {
        store.readable = nothing;
        return store;
      }
    };
    let (at, number, bonds, setting, replaced) = newest;
    if replaced {
      return store;
    }
    if let Some((at, .., false)) = older {
      store.mark_replaced(at);
    }
    store.bonds = bonds;
    store.setting = setting;
    store.number = number;
    store.current = Some(at);
    store.readable = true;
    store
  }

  /// If this fails, the next `open` does it.
  fn mark_replaced(&mut self, page: u32) {
    let at = self.start + page * PAGE + (RECORD - REPLACED) as u32;
    let _ = self.flash.write(at, &[0; REPLACED]);
  }

  fn read(&mut self, page: u32) -> Option<Page> {
    let mut raw = [0; RECORD];
    self.flash.read(self.start + page * PAGE, &mut raw).ok()?;
    if raw.iter().all(|b| *b == 0xFF) {
      return Some(Page::Blank);
    }
    let found = if raw[BODY + CHECK..RECORD - REPLACED] == [0xFF; DONE] {
      Page::Torn
    } else if raw[..4] == MAGIC && raw[BODY..BODY + CHECK] == check(&raw) {
      let number = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
      let mut bonds = [Bonds::default(); HALVES];
      for (i, bonds) in bonds.iter_mut().enumerate() {
        bonds.sure = get(&raw, 2 * i);
        bonds.offered = get(&raw, 2 * i + 1);
      }
      let replaced = raw[RECORD - REPLACED..] != [0xFF; REPLACED];
      Page::Good {
        number,
        bonds,
        setting: raw[SETTING],
        replaced,
      }
    } else {
      Page::Damaged
    };
    raw.zeroize();
    Some(found)
  }

  pub fn get(&self, half: usize) -> Result<Bonds, StorageError> {
    if self.readable {
      Ok(self.bonds[half])
    } else {
      Err(StorageError)
    }
  }

  /// True once the new secrets are on flash and read back. If it fails the old
  /// ones still count.
  pub fn set(&mut self, half: usize, bonds: &Bonds) -> bool {
    if !self.readable {
      return false;
    }
    let mut all = self.bonds;
    all[half] = *bonds;
    self.write(all, self.setting)
  }

  /// A number that is not secret, 0 until it is set.
  pub fn setting(&self) -> u8 {
    self.setting
  }

  pub fn set_setting(&mut self, setting: u8) -> bool {
    self.readable && self.write(self.bonds, setting)
  }

  fn write(&mut self, all: [Bonds; HALVES], setting: u8) -> bool {
    let number = self.number.wrapping_add(1);
    let mut raw = [0; RECORD];
    raw[..4].copy_from_slice(&MAGIC);
    raw[4..8].copy_from_slice(&number.to_le_bytes());
    for (i, bonds) in all.iter().enumerate() {
      put(&mut raw, 2 * i, &bonds.sure);
      put(&mut raw, 2 * i + 1, &bonds.offered);
    }
    raw[SETTING] = setting;
    let sum = check(&raw);
    raw[BODY..BODY + CHECK].copy_from_slice(&sum);

    let next = self.current.map_or(0, |page| 1 - page);
    let at = self.start + next * PAGE;
    let end = at + (BODY + CHECK) as u32;
    let written = self.flash.erase(at, at + PAGE).is_ok()
      && self.flash.write(at, &raw[..BODY + CHECK]).is_ok()
      && self.flash.write(end, &[0; DONE]).is_ok();
    raw.zeroize();
    let same = |page| {
      matches!(
        page,
        Some(Page::Good { number: n, bonds: b, setting: s, replaced: false })
          if n == number && b == all && s == setting
      )
    };
    if !written || !same(self.read(next)) {
      return false;
    }
    self.bonds = all;
    self.setting = setting;
    self.number = number;
    if let Some(old) = self.current.replace(next) {
      self.mark_replaced(old);
    }
    true
  }
}

fn check(raw: &[u8; RECORD]) -> [u8; CHECK] {
  let hash = Sha384::digest(&raw[..BODY]);
  let mut sum = [0; CHECK];
  sum.copy_from_slice(&hash[..CHECK]);
  sum
}

fn put(raw: &mut [u8; RECORD], slot: usize, bond: &Option<Bond>) {
  if let Some(bond) = bond {
    let at = 8 + slot * SLOT;
    raw[at] = 1;
    raw[at + 4..at + SLOT].copy_from_slice(bond);
  }
}

fn get(raw: &[u8; RECORD], slot: usize) -> Option<Bond> {
  let at = 8 + slot * SLOT;
  let mut bond = [0; BOND_LEN];
  bond.copy_from_slice(&raw[at + 4..at + SLOT]);
  (raw[at] == 1).then_some(bond)
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
