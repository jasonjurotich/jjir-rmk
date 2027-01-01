//! What the dongle writes down about the connections of the halves.

use std::cell::Cell;
use std::rc::Rc;

use boardsim::corne::{self, DONGLE, LEFT};
use boardsim::{Fate, MS, World};

const MINUTE: u64 = 60_000 * MS;
const NONE: Vec<String> = vec![];
const NEVER: u32 = 0x1F_FFFF;

#[derive(Debug)]
struct Entry {
  side: u8,
  silent: u32,
  ready: u32,
  first_key: u32,
  strength: u8,
}

/// All of them, the newest first.
fn journal(world: &mut World) -> Vec<Entry> {
  let mut all = vec![];
  for page in 0..8 {
    let answer = world.ask(0x20 + 2 * page);
    let number = |b: &[u8]| b.iter().fold(0, |n, b| n << 7 | u32::from(*b));
    let (entries, rest) = answer[4..].as_chunks::<14>();
    assert!(rest.is_empty());
    assert_eq!(entries.len(), usize::from(answer[3]));
    all.extend(entries.iter().map(|e| Entry {
      side: e[0],
      silent: number(&e[4..7]),
      ready: number(&e[7..10]),
      first_key: number(&e[10..13]),
      strength: e[13],
    }));
  }
  all
}

#[test]
fn a_sleep_and_the_key_that_ends_it() {
  let (mut world, _) = corne::keyboard();
  let first = journal(&mut world);
  println!("{first:?}");
  assert_eq!(first.len(), 2);
  world.tap(1, 5);
  world.tap(1, 6);
  world.run(5 * MINUTE);
  // Both have their first key now.
  assert!(journal(&mut world).iter().all(|e| e.first_key != NEVER));
  world.run(11 * MINUTE);
  assert!(world.boards[LEFT].chip.borrow().is_off());
  world.tap(1, 5);
  world.run(3000 * MS);
  let all = journal(&mut world);
  println!("{:?}", all[0]);
  assert_eq!((all.len(), all[0].side), (3, 1));
  assert!(all[0].silent > 30_000 && all[0].strength < 0x7F);
  assert!(all[0].ready < 1000);
  assert!(all[0].first_key < 100, "the key that woke it");
  assert_eq!(world.problems(), NONE);
}

#[test]
fn no_radio_for_a_moment() {
  let (mut world, _) = corne::keyboard();
  let before = journal(&mut world).len();
  let off = Rc::new(Cell::new(true));
  let there = off.clone();
  world.air = Box::new(move |_, _| {
    if there.get() {
      Fate::Lost
    } else {
      Fate::Intact
    }
  });
  // A weak signal has such gaps: the connections stay.
  world.run(3000 * MS);
  off.set(false);
  world.run(5000 * MS);
  assert_eq!(journal(&mut world).len(), before);
  off.set(true);
  world.run(6000 * MS);
  off.set(false);
  world.run(5000 * MS);
  let all = journal(&mut world);
  println!("{all:?}");
  assert_eq!(all.len(), before + 2, "one per half");
  for entry in &all[..2] {
    assert!((4000..9000).contains(&entry.silent), "{entry:?}");
    assert_eq!(entry.first_key, NEVER);
  }
  // More than it can keep.
  for _ in 0..15 {
    off.set(true);
    world.run(6000 * MS);
    off.set(false);
    world.run(4000 * MS);
  }
  assert_eq!(journal(&mut world).len(), 24);
  world.tap(1, 5);
  assert_eq!(world.typed().len(), 2);
  assert_eq!(world.problems(), NONE);
  assert_eq!(world.boards[DONGLE].restarts, []);
}
