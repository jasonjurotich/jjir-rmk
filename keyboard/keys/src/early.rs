//! The keys typed while a half that just woke up has no connection yet. It
//! sends them afterwards, in the same order, instead of losing them.

/// More than anybody types until then. Presses and releases together stay
/// below RMK's queue (`channel_size` in `keyboard.toml`), because they go into
/// it all at once.
const KEYS: usize = 6;

/// A key and whether it went down.
pub type Change = (u8, u8, bool);

#[derive(Default)]
pub struct Early {
  changes: [Change; 2 * KEYS],
  used: usize,
  keys: usize,
}

impl Early {
  /// A release counts only if its press did, and then there is always room
  /// for it: no key can stay down.
  pub fn add(&mut self, (row, col, down): Change) {
    if down == self.is_down(row, col) || (down && self.keys == KEYS) {
      return;
    }
    self.changes[self.used] = (row, col, down);
    self.used += 1;
    self.keys += usize::from(down);
  }

  pub fn is_down(&self, row: u8, col: u8) -> bool {
    let mut latest = self.all().iter().rev();
    latest
      .find(|c| (c.0, c.1) == (row, col))
      .is_some_and(|c| c.2)
  }

  pub fn all(&self) -> &[Change] {
    &self.changes[..self.used]
  }
}

#[cfg(test)]
mod tests {
  use super::{Early, KEYS};

  #[test]
  fn keeps_the_order() {
    let mut early = Early::default();
    let typed = [(1, 5, true), (2, 3, true), (1, 5, false), (2, 3, false)];
    for change in typed {
      early.add(change);
    }
    assert_eq!(early.all(), typed);
    early.add((1, 5, true));
    assert!(early.is_down(1, 5) && !early.is_down(2, 3));
  }

  #[test]
  fn too_many_keys_leave_none_down() {
    let mut early = Early::default();
    for col in 0..20 {
      early.add((0, col, true));
    }
    for col in 0..20 {
      early.add((0, col, false));
    }
    assert_eq!(early.all().len(), 2 * KEYS);
    assert!((0..20).all(|col| !early.is_down(0, col)));
  }

  #[test]
  fn a_release_alone_is_nothing() {
    let mut early = Early::default();
    early.add((0, 0, false));
    assert!(early.all().is_empty());
  }
}
