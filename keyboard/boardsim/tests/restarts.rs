//! Power cuts at any moment, and boards that freeze.

use boardsim::corne::{self, DONGLE, LEFT, RIGHT};
use boardsim::{MS, World};

const NONE: Vec<String> = vec![];

fn cut(world: &mut World, i: usize, time: u64) {
  if i == DONGLE {
    world.boards[i].chip.borrow_mut().set_plug(false);
  }
  world.boards[i].power(false);
  world.run(time);
  world.boards[i].power(true);
  if i == DONGLE {
    world.plug(DONGLE);
  }
}

/// Taps a key of each half until both arrive; how long that took, in ms.
fn both_type(world: &mut World, limit: u64) -> Option<u64> {
  let start = world.now;
  let mut both = [false; 2];
  world.taken(DONGLE);
  while both != [true; 2] {
    if world.now - start > limit * MS {
      println!("typed: {both:?}");
      return None;
    }
    world.tap(1, 5);
    world.tap(1, 6);
    for (_, report) in world.typed() {
      both[0] |= report[2] == 10;
      both[1] |= report[2] == 11;
    }
  }
  Some((world.now - start) / MS)
}

/// Thirty power cuts, short and long, at uneven moments.
#[test]
fn thirty_power_cuts() {
  let (mut world, _) = corne::keyboard();
  let mut worst = 0;
  for n in 0..30_u64 {
    let i = (n % 3) as usize;
    world.run((n * 677) % 1900 * MS);
    cut(
      &mut world,
      i,
      [2, 150, 900, 3100][(n / 3 % 4) as usize] * MS,
    );
    // Every third time another board goes too, before the first is ready.
    if n % 3 == 2 {
      world.run((n * 37) % 400 * MS);
      cut(&mut world, (i + 1 + n as usize % 2) % 3, 300 * MS);
    }
    let time = both_type(&mut world, 15_000);
    worst = worst.max(time.unwrap_or_else(|| panic!("cut {n} of board {i}")));
    assert_eq!(world.problems(), NONE);
    world.boards.iter_mut().for_each(|b| b.restarts.clear());
  }
  println!("both type again after at most {worst} ms");
}

fn new_boards() -> World {
  let mut world = World::new();
  world.add("dongle", "dongle");
  world.add("left", "left");
  world.run(40 * MS);
  world.add("right", "right");
  world.plug(DONGLE);
  world
}

/// The power goes while the boards pair, close to the moment when `victim`
/// stores its secret. They must still end up as one keyboard.
fn cut_while_pairing(victim: usize) {
  let mut world = new_boards();
  assert!(world.wait(20_000 * MS, |w| w.paired(victim)).is_some());
  let stored = world.now;
  let mut failed = vec![];
  for ms in [-900, -300, -100, -30, -8, -2, -1, 0, 1, 3, 10, 40, 200] {
    let mut world = new_boards();
    world.run_until(stored.saturating_add_signed(ms * MS as i64));
    cut(&mut world, victim, 500 * MS);
    let time = both_type(&mut world, 30_000);
    println!("board {victim}, {ms} ms: types after {time:?} ms");
    if time.is_none() || world.problems() != NONE {
      let stored = [0, 1, 2].map(|i| world.paired(i));
      failed.push((ms, stored, world.problems()));
    }
  }
  assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn dongle_cut_while_pairing() {
  cut_while_pairing(DONGLE);
}

#[test]
fn left_cut_while_pairing() {
  cut_while_pairing(LEFT);
}

#[test]
fn right_cut_while_pairing() {
  cut_while_pairing(RIGHT);
}

/// The watchdog restarts a frozen board of the real keyboard.
#[test]
fn a_frozen_board_comes_back() {
  for i in [DONGLE, LEFT, RIGHT] {
    let (mut world, _) = corne::keyboard();
    world.boards[i].hung = true;
    let time = world.wait(60_000 * MS, |w| !w.boards[i].restarts.is_empty());
    println!("board {i}: restarts after {:?} ms", time.map(|t| t / MS));
    assert!(
      time.is_some_and(|t| t < 7000 * MS),
      "board {i} stays frozen"
    );
    if i == DONGLE {
      world.plug(DONGLE);
    }
    let time = both_type(&mut world, 15_000);
    println!("board {i}: types after {time:?} ms more");
    assert!(time.is_some(), "board {i}");
    assert!(!world.boards[i].in_bootloader);
  }
}

/// An update from the Mac does not stop the watchdog, and the new firmware
/// cannot change its time: it must live with it.
#[test]
fn the_watchdog_of_older_firmware() {
  let (mut world, _) = corne::keyboard();
  for i in [DONGLE, LEFT, RIGHT] {
    world.boards[i].chip.borrow_mut().old_watchdog(35);
    world.boards[i].restart("software");
  }
  world.plug(DONGLE);
  assert!(both_type(&mut world, 15_000).is_some());
  world.run(80_000 * MS);
  assert!(both_type(&mut world, 15_000).is_some());
  // Only the restarts from above.
  assert_eq!(world.problems().len(), 3, "{:?}", world.problems());
}
