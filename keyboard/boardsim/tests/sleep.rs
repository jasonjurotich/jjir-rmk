//! A half turns itself off after 15 minutes without a key; any key wakes it.

use boardsim::corne::{self, DONGLE, LEFT, RIGHT};
use boardsim::{MS, World};

const MINUTE: u64 = 60_000 * MS;
const NONE: Vec<String> = vec![];
const NONE_TYPED: [u8; 0] = [];

fn off(world: &World, i: usize) -> bool {
  world.boards[i].chip.borrow().is_off()
}

fn keys(world: &mut World) -> Vec<u8> {
  world.typed().iter().map(|(_, r)| r[2]).collect()
}

#[test]
fn both_sleep_and_one_key_wakes_its_half() {
  let (mut world, _) = corne::keyboard();
  world.tap(1, 5);
  world.tap(1, 6);
  assert_eq!(keys(&mut world), [10, 0, 11, 0]);
  world.run(14 * MINUTE + 50_000 * MS);
  assert!(!off(&world, LEFT) && !off(&world, RIGHT));
  world.run(20_000 * MS);
  assert!(off(&world, LEFT) && off(&world, RIGHT));

  // Off is off: nothing runs and nothing is sent.
  let use_of = |w: &World| {
    let used = w.boards[LEFT].chip.borrow().used_so_far();
    [used.processor, used.crystal, used.receiving, used.sending]
  };
  let (before, frames) = (use_of(&world), world.frames);
  world.run(MINUTE);
  assert_eq!((use_of(&world), world.frames), (before, frames));

  // The key that wakes it, as short as a normal tap.
  let start = world.now;
  world.tap(1, 5);
  assert!(!off(&world, LEFT) && off(&world, RIGHT));
  world.run(3000 * MS);
  let typed = world.typed();
  let times: Vec<_> = typed.iter().map(|(at, _)| (at - start) / MS).collect();
  println!("the key that woke it: {typed:?} after {times:?} ms");
  assert_eq!(typed.iter().map(|(_, r)| r[2]).collect::<Vec<_>>(), [10, 0]);
  assert!(times[0] < 1000, "too late: {times:?} ms");
  world.tap(1, 5);
  assert_eq!(keys(&mut world), [10, 0]);
  world.key(1, 6, true);
  held(&mut world, (1, 6), 11);
  world.tap(1, 6);
  assert_eq!(keys(&mut world), [11, 0]);
  assert_eq!(world.boards[DONGLE].restarts, []);
  assert_eq!(world.problems(), NONE);
}

/// Fast typing wakes a half: nothing is lost, doubled or out of order, and a
/// key that is still down stays down.
#[test]
fn a_word_typed_while_it_wakes() {
  let (mut world, _) = corne::keyboard();
  world.run(16 * MINUTE);
  assert!(off(&world, LEFT));
  keys(&mut world);
  for col in [5, 4, 3] {
    world.key(1, col, true);
    world.run(45 * MS);
    world.key(1, col, false);
    world.run(45 * MS);
  }
  world.key(1, 5, true);
  world.run(3000 * MS);
  let typed = keys(&mut world);
  world.key(1, 5, false);
  world.run(100 * MS);
  println!("{typed:?}");
  assert_eq!(typed.len(), 7, "{typed:?}");
  assert_eq!((typed[0], typed[1], typed[6]), (10, 0, 10));
  assert!(typed[2] != 0 && typed[4] != 0 && typed[2] != typed[4]);
  assert_eq!((typed[3], typed[5]), (0, 0));
  assert_eq!(keys(&mut world), [0]);
  assert_eq!(world.problems(), NONE);
}

/// How short may the tap be? A normal one lasts 50 to 120 ms.
#[test]
fn a_short_tap_that_wakes_it() {
  let (mut world, _) = corne::keyboard();
  for time in [30, 20, 15, 10] {
    world.run(16 * MINUTE);
    assert!(off(&world, LEFT));
    keys(&mut world);
    world.key(1, 5, true);
    world.run(time * MS);
    world.key(1, 5, false);
    world.run(3000 * MS);
    let typed = keys(&mut world);
    println!("tap of {time} ms: {typed:?}");
    assert!(typed == [10, 0] || (time < 20 && typed.is_empty()));
  }
}

/// The Mac comes back much later: what woke the half then is not typed.
#[test]
fn an_old_key_is_forgotten() {
  let (mut world, _) = corne::keyboard();
  world.run(16 * MINUTE);
  world.boards[DONGLE].power(false);
  world.tap(1, 5);
  world.run(6000 * MS);
  world.boards[DONGLE].power(true);
  world.plug(DONGLE);
  world.run(12_000 * MS);
  assert_eq!(keys(&mut world), NONE_TYPED);
  world.tap(1, 5);
  assert_eq!(keys(&mut world), [10, 0]);
}

/// A half that starts with a key down, as after its sleep, types it.
#[test]
fn a_key_held_at_the_start() {
  let (mut world, _) = corne::keyboard();
  world.boards[LEFT].power(false);
  world.run(2000 * MS);
  world.key(1, 5, true);
  world.boards[LEFT].power(true);
  held(&mut world, (1, 5), 10);
}

/// The key is down since now; it must arrive once, soon.
fn held(world: &mut World, (row, col): (usize, usize), code: u8) {
  let start = world.now;
  world.run(3000 * MS);
  let typed = world.typed();
  println!(
    "held key: {:?} ms",
    typed.first().map(|t| (t.0 - start) / MS)
  );
  assert!(typed.len() == 1 && typed[0].1[2] == code, "{typed:?}");
  assert!(typed[0].0 - start < 1500 * MS);
  world.key(row, col, false);
  world.run(100 * MS);
  assert_eq!(keys(world), [0]);
}

#[test]
fn every_key_wakes_it() {
  let mut world = World::new();
  for (i, file) in ["left", "left", "right"].into_iter().enumerate() {
    world.add(["-", "left", "right"][i], file);
  }
  world.run(16 * MINUTE);
  for row in 0..4 {
    for col in 0..12 {
      let half = if col < 6 { LEFT } else { RIGHT };
      let wakes = |w: &World| w.boards[half].chip.borrow().wakes();
      assert!(off(&world, half) && !wakes(&world));
      world.key(row, col, true);
      assert!(wakes(&world), "row {row} column {col}");
      world.key(row, col, false);
    }
  }
  assert_eq!(world.problems(), NONE);
}

/// In a bag: it sleeps with the key down and does not wake by itself.
#[test]
fn a_key_that_stays_down() {
  let (mut world, _) = corne::keyboard();
  world.key(1, 5, true);
  world.run(16 * MINUTE);
  assert!(off(&world, LEFT));
  world.run(5 * MINUTE);
  assert!(off(&world, LEFT) && world.boards[LEFT].restarts.is_empty());
  assert_eq!(keys(&mut world), [10, 0], "released on the computer");
  // Another row still wakes it, and so does letting go.
  world.key(2, 5, true);
  assert!(world.boards[LEFT].chip.borrow().wakes());
  world.key(2, 5, false);
  world.key(1, 5, false);
  world.run(3000 * MS);
  assert!(!off(&world, LEFT));
  keys(&mut world);
  world.tap(1, 5);
  assert_eq!(keys(&mut world), [10, 0]);
  assert_eq!(world.problems(), NONE);
}

#[test]
fn every_key_starts_the_time_again() {
  let mut world = World::new();
  world.add("-", "right");
  world.add("left", "left");
  world.run(10 * MINUTE);
  world.tap(1, 5);
  world.run(10 * MINUTE);
  assert!(!off(&world, LEFT) && off(&world, DONGLE));
  world.run(6 * MINUTE);
  assert!(off(&world, LEFT));
}

/// The Mac is off or the XIAO is out: the halves must not search all night.
#[test]
fn without_the_dongle() {
  let (mut world, _) = corne::keyboard();
  world.boards[DONGLE].power(false);
  world.run(16 * MINUTE);
  assert!(off(&world, LEFT) && off(&world, RIGHT));
  world.boards[DONGLE].power(true);
  world.plug(DONGLE);
  world.tap(1, 5);
  world.run(4000 * MS);
  keys(&mut world);
  world.tap(1, 5);
  assert_eq!(keys(&mut world), [10, 0]);
}

/// Shift, held while the dongle was away.
#[test]
fn a_held_key_after_a_new_connection() {
  let (mut world, _) = corne::keyboard();
  world.key(1, 5, true);
  world.run(500 * MS);
  assert_eq!(keys(&mut world), [10]);
  world.boards[DONGLE].power(false);
  world.run(3000 * MS);
  world.boards[DONGLE].power(true);
  world.plug(DONGLE);
  world.run(6000 * MS);
  assert_eq!(keys(&mut world), [10], "once");
  world.key(1, 5, false);
  world.run(100 * MS);
  assert_eq!(keys(&mut world), [0]);
}

/// Only switching a half on lets it look for a partner, not waking it.
#[test]
fn waking_does_not_allow_pairing() {
  let mut world = World::new();
  let half = world.add("half", "left");
  world.run(16 * MINUTE);
  assert!(off(&world, half));
  let press = |world: &World, down: bool| {
    let mut chip = world.boards[half].chip.borrow_mut();
    let (row, col) = ((0, 24), (1, 11));
    if down {
      chip.press(row, col);
    } else {
      chip.release(row, col);
    }
  };
  press(&world, true);
  world.run(40 * MS);
  press(&world, false);
  assert!(!off(&world, half));
  world.add("dongle", "dongle");
  world.run(20_000 * MS);
  assert!(!world.paired(half), "paired after waking");
  world.boards[half].power(false);
  world.run(1000 * MS);
  world.boards[half].power(true);
  let paired = world.wait(20_000 * MS, |w| w.paired(half));
  assert!(paired.is_some(), "not paired after power-on");
}
