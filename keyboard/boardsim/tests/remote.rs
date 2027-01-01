//! Boards on USB can be given new firmware without touching them.

use boardsim::corne::DONGLE;
use boardsim::{MS, World, firmware};

const HALF: usize = 1;
const FLASH: [u8; 8] = [4, 0xF0, 0x7D, 0x5A, 6, 7, 0xF7, 0];
const FREEZE: [u8; 8] = [4, 0xF0, 0x7D, 0x5A, 6, 13, 0xF7, 0];

fn pair() -> World {
  let mut world = World::new();
  world.add("dongle", "test-dongle");
  world.add("player", "test-half-that-plays");
  let dongle = world.plug(DONGLE);
  let half = world.plug(HALF);
  println!("{:?} {:?}", dongle.names, half.names);
  assert_eq!(dongle.names[1], "Corne TEST");
  assert_eq!(half.names[1], "Corne TEST half");
  // The number of the chip in full, as the bootloader shows it.
  assert!(dongle.names[2].len() == 16 && half.names[2].len() == 16);
  world.run(5000 * MS);
  world
}

fn notes(world: &mut World) -> usize {
  let all = world.taken(DONGLE).into_iter();
  all.filter(|(_, ep, d)| *ep == 3 && d[1] == 0x90).count()
}

#[test]
fn the_mac_asks_for_it() {
  let mut world = pair();
  for (i, file) in [(DONGLE, "test-dongle"), (HALF, "test-half-that-plays")] {
    assert!(!world.boards[i].in_bootloader);
    let ep = 1 + usize::from(i == DONGLE);
    world.give(i, ep, &FLASH);
    world.run(100 * MS);
    assert!(world.boards[i].in_bootloader);
    world.boards[i].chip.borrow_mut().set_plug(false);
    world.boards[i].flash(&firmware(file));
    world.plug(i);
  }
  world.run(8000 * MS);
  notes(&mut world);
  world.run(5000 * MS);
  let played = notes(&mut world);
  println!("{played} notes in 5 s after flashing both");
  assert!((49..=51).contains(&played));
}

#[test]
fn a_hung_board_waits_for_new_firmware() {
  for i in [DONGLE, HALF] {
    let mut world = pair();
    world.boards[i].hung = true;
    let time = world.wait(60_000 * MS, |w| w.boards[i].in_bootloader);
    println!(
      "board {i} hung: ready after {:?} s",
      time.map(|t| t / MS / 1000)
    );
    assert!(time.is_some());
    // Once: the next start is a normal one.
    world.boards[i].power(true);
    world.run(3000 * MS);
    assert!(!world.boards[i].in_bootloader);
  }
}

/// The same as above, but the program itself stands still.
#[test]
fn frozen_on_request() {
  for (i, ep) in [(DONGLE, 2), (HALF, 1)] {
    let mut world = pair();
    world.give(i, ep, &FREEZE);
    let time = world.wait(60_000 * MS, |w| w.boards[i].in_bootloader);
    println!(
      "board {i} frozen: ready after {:?} ms",
      time.map(|t| t / MS)
    );
    assert!(time.is_some_and(|t| t < 7000 * MS));
  }
}

#[test]
fn a_board_that_no_computer_sees() {
  for file in ["test-dongle", "test-half-that-plays"] {
    let mut world = World::new();
    world.add("board", file);
    world.run(100_000 * MS);
    assert!(!world.boards[0].in_bootloader, "without USB power it stays");
    world.boards[0].chip.borrow_mut().set_plug(true);
    let time = world.wait(80_000 * MS, |w| w.boards[0].in_bootloader);
    println!("{file}: after {:?} s", time.map(|t| t / MS / 1000));
    assert!(time.is_some());
  }
}

/// The dongle of the keyboard does nothing of this on request.
#[test]
fn the_real_keyboard() {
  let mut world = World::new();
  world.add("dongle", "dongle");
  world.plug(DONGLE);
  for kind in [7, 9, 13, 17] {
    world.give(DONGLE, 2, &[4, 0xF0, 0x7D, 0x5A, 6, kind, 0xF7, 0]);
    world.run(8000 * MS);
  }
  assert!(world.boards[DONGLE].restarts.is_empty());
  // A hang is no reason to wait in the bootloader: it must type again.
  world.boards[DONGLE].hung = true;
  world.run(10_000 * MS);
  assert_eq!(world.boards[DONGLE].restarts.len(), 1);
  assert!(!world.boards[DONGLE].in_bootloader);
}

/// The test half has no keys, so its sleep ends at once.
#[test]
fn a_nap() {
  let mut world = pair();
  world.give(HALF, 1, &[4, 0xF0, 0x7D, 0x5A, 6, 9, 0xF7, 0]);
  world.run(50 * MS);
  let why: Vec<_> = world.boards[HALF].restarts.iter().map(|r| &*r.1).collect();
  assert_eq!(why, ["woken"]);
  world.plug(HALF);
  world.run(5000 * MS);
  assert!(!world.boards[HALF].in_bootloader);
  notes(&mut world);
  world.run(5000 * MS);
  assert!((49..=51).contains(&notes(&mut world)));
  // Never the XIAO: nothing there could wake it.
  world.give(DONGLE, 2, &[4, 0xF0, 0x7D, 0x5A, 6, 9, 0xF7, 0]);
  world.run(1000 * MS);
  assert!(world.boards[DONGLE].restarts.is_empty());
}
