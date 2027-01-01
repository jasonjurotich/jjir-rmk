//! The radio strength keys on the mouse layer, and the strong second try.

use std::cell::RefCell;
use std::rc::Rc;

use boardsim::corne::{self, DONGLE, LEFT, RIGHT};
use boardsim::{Fate, MS, World};

const THUMB: usize = 3;
const T: usize = 0;
const G: usize = 1;
const B: usize = 2;

type Sent = Rc<RefCell<Vec<(usize, i8)>>>;

/// Everything sent from now on: board and dBm.
fn listen(world: &mut World) -> Sent {
  let sent = Sent::default();
  let all = sent.clone();
  let mut last = 0;
  world.air = Box::new(move |frame, _| {
    if frame.id != last {
      last = frame.id;
      all.borrow_mut().push((frame.from, frame.power));
    }
    Fate::Intact
  });
  sent
}

/// The strength of each half; both send at least once per second. Now and then
/// they disturb each other, and the second try is stronger.
fn strengths(world: &mut World) -> [i8; 2] {
  let sent = listen(world);
  world.run(2500 * MS);
  let sent = sent.borrow();
  assert!(sent.iter().all(|s| s.0 != DONGLE || s.1 == 8));
  [LEFT, RIGHT].map(|half| {
    let all: Vec<i8> =
      sent.iter().filter(|s| s.0 == half).map(|s| s.1).collect();
    // The signs of life of both halves can meet once.
    let strong = all.iter().filter(|p| **p != all[0]).count();
    assert!(all.len() >= 2 && strong <= 1, "{all:?}");
    assert!(all.iter().all(|p| *p == all[0] || *p == 8), "{all:?}");
    all[0]
  })
}

fn choose(world: &mut World, row: usize) {
  world.tap(THUMB, 6);
  world.run(100 * MS);
  world.typed();
  world.tap(row, 5);
  world.run(3000 * MS);
  assert_eq!(world.typed(), []);
  world.tap(THUMB, 6);
  world.run(100 * MS);
}

#[test]
fn three_keys() {
  let (mut world, _) = corne::keyboard();
  assert_eq!(strengths(&mut world), [0, 0]);
  for (row, dbm) in [(T, 8), (B, -8), (G, 0), (B, -8), (T, 8)] {
    choose(&mut world, row);
    assert_eq!(strengths(&mut world), [dbm, dbm]);
  }
  assert_eq!(world.problems(), Vec::<String>::new());
}

#[test]
fn the_choice_stays() {
  let (mut world, _) = corne::keyboard();
  choose(&mut world, B);
  for board in [LEFT, RIGHT, DONGLE] {
    world.boards[board].power(false);
    world.run(3000 * MS);
    world.boards[board].power(true);
    if board == DONGLE {
      world.plug(DONGLE);
    }
    world.run(8000 * MS);
    assert_eq!(strengths(&mut world), [-8, -8], "board {board}");
  }
}

#[test]
fn a_lost_message_is_repeated_strongly() {
  let (mut world, _) = corne::keyboard();
  world.run(1000 * MS);
  let sent = Sent::default();
  let all = sent.clone();
  let mut lost = false;
  world.air = Box::new(move |frame, _| {
    if frame.from != LEFT {
      return Fate::Intact;
    }
    // The dongle hears it first, then the other half.
    if all.borrow().last() != Some(&(frame.id as usize, frame.power)) {
      all.borrow_mut().push((frame.id as usize, frame.power));
      lost = !lost && all.borrow().len() == 1;
    }
    if lost { Fate::Lost } else { Fate::Intact }
  });
  world.typed();
  world.tap(1, 5);
  world.run(2500 * MS);
  assert_eq!(world.typed().len(), 2);
  let powers: Vec<i8> = sent.borrow().iter().map(|s| s.1).collect();
  assert_eq!(powers[..2], [0, 8], "{powers:?}");
  assert!(powers[2..].iter().all(|p| *p == 0), "{powers:?}");
}
