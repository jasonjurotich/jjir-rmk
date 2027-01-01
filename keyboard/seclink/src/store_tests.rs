use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::vec::Vec;

use embedded_storage::nor_flash::{
  ErrorType, NorFlash, NorFlashErrorKind, ReadNorFlash,
};

use super::*;

const START: u32 = 3 * PAGE;

/// Flash that survives a "power cut" after a number of steps (one page erase
/// in eight pieces, or one word).
#[derive(Clone)]
struct Flash {
  bytes: Rc<RefCell<Vec<u8>>>,
  steps_left: Rc<Cell<Option<usize>>>,
  steps: Rc<Cell<usize>>,
}

impl Flash {
  fn new() -> Self {
    Self {
      bytes: Rc::new(RefCell::new(std::vec![0xFF; 6 * PAGE as usize])),
      steps_left: Rc::default(),
      steps: Rc::default(),
    }
  }
  fn step(&self) -> Result<(), NorFlashErrorKind> {
    self.steps.set(self.steps.get() + 1);
    match self.steps_left.get() {
      Some(0) => Err(NorFlashErrorKind::Other),
      Some(n) => {
        self.steps_left.set(Some(n - 1));
        Ok(())
      }
      None => Ok(()),
    }
  }
}

impl ErrorType for Flash {
  type Error = NorFlashErrorKind;
}

impl ReadNorFlash for Flash {
  const READ_SIZE: usize = 1;
  fn read(&mut self, at: u32, out: &mut [u8]) -> Result<(), Self::Error> {
    let at = at as usize;
    out.copy_from_slice(&self.bytes.borrow()[at..at + out.len()]);
    Ok(())
  }
  fn capacity(&self) -> usize {
    self.bytes.borrow().len()
  }
}

impl NorFlash for Flash {
  const WRITE_SIZE: usize = 4;
  const ERASE_SIZE: usize = PAGE as usize;
  fn erase(&mut self, from: u32, to: u32) -> Result<(), Self::Error> {
    assert!(from >= START && to <= START + SIZE, "outside our pages");
    assert!(from.is_multiple_of(PAGE) && to.is_multiple_of(PAGE));
    let piece = (to - from) as usize / 8;
    for n in 0..8 {
      self.step()?;
      let at = from as usize + n * piece;
      self.bytes.borrow_mut()[at..at + piece].fill(0xFF);
    }
    Ok(())
  }
  fn write(&mut self, at: u32, data: &[u8]) -> Result<(), Self::Error> {
    assert!(at.is_multiple_of(4) && data.len().is_multiple_of(4));
    for (n, word) in data.chunks(4).enumerate() {
      self.step()?;
      let at = at as usize + 4 * n;
      for (cell, new) in self.bytes.borrow_mut()[at..].iter_mut().zip(word) {
        *cell &= *new;
      }
    }
    Ok(())
  }
}

fn bonds(sure: u8, offered: u8) -> Bonds {
  let some = |b| (b != 0).then_some([b; BOND_LEN]);
  Bonds {
    sure: some(sure),
    offered: some(offered),
  }
}

#[test]
fn keeps_both_halves() {
  let flash = Flash::new();
  let mut store = Store::open(flash.clone(), START);
  assert_eq!(store.get(0), Ok(Bonds::default()));
  for n in 1..20 {
    assert!(store.set(0, &bonds(n, 0)));
    assert!(store.set(1, &bonds(0, n + 100)));
    store = Store::open(flash.clone(), START);
    assert_eq!(store.get(0), Ok(bonds(n, 0)));
    assert_eq!(store.get(1), Ok(bonds(0, n + 100)));
  }
}

#[test]
fn keeps_the_setting() {
  let flash = Flash::new();
  let mut store = Store::open(flash.clone(), START);
  assert_eq!(store.setting(), 0);
  assert!(store.set(0, &bonds(1, 0)));
  assert!(store.set_setting(2));
  assert!(store.set(1, &bonds(3, 4)));
  let store = Store::open(flash.clone(), START);
  assert_eq!(store.setting(), 2);
  assert_eq!(store.get(0), Ok(bonds(1, 0)));
  assert_eq!(store.get(1), Ok(bonds(3, 4)));
}

/// Whatever the moment of the power cut: afterwards the old or the new secret
/// is there, never nothing and never an error.
#[test]
fn survives_a_power_cut_at_every_step() {
  for writes_before in 0..4u8 {
    for cut in 0.. {
      let flash = Flash::new();
      let mut store = Store::open(flash.clone(), START);
      for n in 0..writes_before {
        assert!(store.set(0, &bonds(n + 1, 0)));
      }
      flash.steps_left.set(Some(cut));
      let saved = store.set(0, &bonds(99, 0));
      flash.steps_left.set(None);
      let mut store = Store::open(flash.clone(), START);
      let found = store.get(0).unwrap();
      let old = bonds(writes_before, 0);
      assert!(found == old || found == bonds(99, 0), "cut {cut}");
      if saved {
        assert_eq!(found, bonds(99, 0));
        assert!(cut > 40, "a whole save has more steps");
        break;
      }
      assert!(store.set(0, &bonds(50, 0)), "works again, cut {cut}");
      let store = Store::open(flash, START);
      assert_eq!(store.get(0), Ok(bonds(50, 0)));
    }
  }
}

#[test]
fn damage_is_an_error_and_not_an_empty_store() {
  for byte in 0..BODY + CHECK {
    let flash = Flash::new();
    assert!(Store::open(flash.clone(), START).set(0, &bonds(7, 0)));
    flash.bytes.borrow_mut()[START as usize + byte] ^= 0x10;
    let mut store = Store::open(flash, START);
    assert_eq!(store.get(0), Err(StorageError), "byte {byte}");
    assert!(!store.set(0, &bonds(8, 0)));
  }
}

#[test]
fn an_older_page_never_wins() {
  let flash = Flash::new();
  let mut store = Store::open(flash.clone(), START);
  store.number = u32::MAX - 3;
  for n in 1..10 {
    assert!(store.set(1, &bonds(n, 0)));
    assert_eq!(Store::open(flash.clone(), START).get(1), Ok(bonds(n, 0)));
  }
}

/// Losing the newest record must not bring the older one back: that one may
/// say "not paired yet".
#[test]
fn losing_the_newest_record_is_an_error() {
  let wipe = |bytes: &mut [u8], how: u8| match how {
    0 => bytes[100] ^= 1,
    1 => bytes[..RECORD].fill(0xFF),
    _ => bytes[..RECORD].fill(0),
  };
  for how in 0..3 {
    for saves in 2..5u8 {
      for newest in [true, false] {
        let flash = Flash::new();
        let mut store = Store::open(flash.clone(), START);
        for n in 1..=saves {
          assert!(store.set(0, &bonds(n, 0)));
        }
        let page = u32::from(saves - 1) % 2;
        let page = if newest { page } else { 1 - page };
        let at = (START + page * PAGE) as usize;
        wipe(&mut flash.bytes.borrow_mut()[at..], how);
        let expected = if newest {
          Err(StorageError)
        } else {
          Ok(bonds(saves, 0))
        };
        assert_eq!(Store::open(flash, START).get(0), expected);
      }
    }
  }
}
