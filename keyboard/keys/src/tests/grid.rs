//! The pointer grid: which letters go where.

use rmk::types::action::Action;

use crate::grid::{Device, Grid, Jump, Key};
use crate::pointer::FULL;
use crate::strength::Strength;

/// The last jump, and it is the only one that is not a sign.
fn typed(grid: &mut Grid, letters: &str) -> Option<Jump> {
  let mut last = None;
  for c in letters.bytes() {
    let n = match c {
      b',' => 26,
      b'.' => 27,
      c => c - b'a',
    };
    last = grid.press(Key::Letter(n));
    assert!(last.is_none_or(|j| part(j.y) == 25 || !grid.is_open()));
  }
  last
}

/// In thousandths of the screen.
fn part(place: u16) -> u32 {
  (u32::from(place) * 1000 + u32::from(FULL) / 2) / u32::from(FULL)
}

#[test]
fn every_code_is_one_key() {
  for code in 0..=255 {
    let all = [
      Key::from_code(code).is_some(),
      Strength::from_code(code).is_some(),
      midi::Key::from_code(code).is_some(),
    ];
    assert!(all.iter().filter(|b| **b).count() < 2, "{code}");
    if let Some(key) = Key::from_code(code) {
      assert_eq!(key.action(), Action::User(code));
    }
  }
}

#[test]
fn two_letters() {
  let mut grid = Grid::default();
  // Closed: letters are nothing to it.
  assert_eq!(typed(&mut grid, "aa"), None);
  for (device, letters, x, y) in [
    (Device::Phone, "aa", 42, 19),
    (Device::Phone, "lz", 958, 981),
    (Device::PhoneSideways, "zl", 981, 958),
    (Device::Pad, "..", 982, 982),
    (Device::Pad, "a,", 18, 946),
    // The iPhone has no column p.
    (Device::Phone, "plz", 958, 981),
  ] {
    grid.press(Key::Open(device));
    assert!(grid.is_open());
    let jump = typed(&mut grid, letters).expect(letters);
    assert_eq!((part(jump.x), part(jump.y)), (x, y), "{letters}");
    assert!(jump.click && !grid.is_open());
  }
}

#[test]
fn back_close_and_no_click() {
  let mut grid = Grid::default();
  grid.press(Key::Open(Device::Phone));
  typed(&mut grid, "c");
  grid.press(Key::Back);
  grid.press(Key::NoClick);
  let jump = typed(&mut grid, "aa").unwrap();
  assert_eq!((part(jump.x), jump.click), (42, false));
  grid.press(Key::Open(Device::Phone));
  typed(&mut grid, "c");
  grid.press(Key::Close);
  assert_eq!(typed(&mut grid, "aa"), None);
  // Opened again: from the start, with a click.
  grid.press(Key::Open(Device::Phone));
  assert!(typed(&mut grid, "aa").unwrap().click);
}

#[test]
fn the_pointer_shows_it() {
  let mut grid = Grid::default();
  let place =
    |jump: Option<Jump>| jump.map(|j| (part(j.x), part(j.y), j.click));
  let top = Some((500, 25, false));
  assert_eq!(place(grid.press(Key::Open(Device::Phone))), top);
  assert_eq!(place(typed(&mut grid, "a")), Some((42, 25, false)));
  assert_eq!(place(grid.press(Key::Back)), top);
  // R: off, for every device, until it is pressed again.
  let below = grid.press(Key::Signs).expect("an answer");
  assert_eq!(
    (part(below.x), part(below.y), below.click),
    (500, 975, false)
  );
  for device in [Device::Phone, Device::PhoneSideways, Device::Pad] {
    assert_eq!(grid.press(Key::Open(device)), None);
    assert_eq!(typed(&mut grid, "a"), None);
    assert_eq!(grid.press(Key::Back), None);
    assert!(typed(&mut grid, "la").is_some_and(|j| j.click));
  }
  assert_eq!(place(grid.press(Key::Signs)), top);
  assert_eq!(place(grid.press(Key::Open(Device::PadSideways))), top);
}
