//! The left middle thumb opens the right grid wherever the keyboard is.

use boardsim::corne::{self, DONGLE};
use boardsim::{MS, World};

const L: (usize, usize) = (1, 9);
const W: (usize, usize) = (0, 2);
const X: (usize, usize) = (2, 2);
const F: (usize, usize) = (1, 4);
const Z: (usize, usize) = (2, 1);
const THUMB: (usize, usize) = (3, 4);

const GRID_APP: u8 = 0;
const PHONE: u8 = 1;
const PAD_SIDEWAYS: u8 = 4;
const DESK: u8 = 5;

fn here(world: &mut World, n: u8) -> Vec<(u64, usize, Vec<u8>)> {
  let packets = [4, 0xF0, 0x7D, 0x5A, 7, 0x34, n, 0xF7];
  world.taken(DONGLE);
  world.give(DONGLE, 2, &packets);
  world.run(50 * MS);
  world.taken(DONGLE)
}

/// What it opens, as the board says it and as the thumb does it.
fn opens(world: &mut World) -> u8 {
  let answer = here(world, 0);
  let answer = answer.iter().find(|p| p.1 == 3).expect("an answer");
  let [4, 0xF0, 0x7D, 0x5A, 7, 0x35, n, 0xF7] = answer.2[..] else {
    panic!("{answer:x?}");
  };
  world.tap(THUMB.0, THUMB.1);
  world.run(300 * MS);
  let all = world.taken(DONGLE);
  let grid_app = all.iter().any(|r| r.1 == 1 && r.2[..3] == [9, 0, 0x2B]);
  let grid = all.iter().any(|r| r.1 == 4);
  assert_eq!((grid_app, grid), (n == GRID_APP, n != GRID_APP), "{n}");
  if grid {
    // Again: closed.
    world.tap(THUMB.0, THUMB.1);
    world.run(300 * MS);
    world.taken(DONGLE);
  }
  // Held it is Cmd.
  world.key(THUMB.0, THUMB.1, true);
  world.run(500 * MS);
  world.tap(0, 1);
  world.key(THUMB.0, THUMB.1, false);
  world.run(200 * MS);
  let all = world.taken(DONGLE);
  assert!(all.iter().any(|r| r.1 == 1 && r.2[..3] == [8, 0, 20]));
  n
}

fn on_mouse_layer(world: &mut World, key: (usize, usize)) {
  world.key(L.0, L.1, true);
  world.run(300 * MS);
  world.tap(key.0, key.1);
  world.key(L.0, L.1, false);
  world.run(100 * MS);
}

/// Opens a grid and uses it.
fn use_grid(world: &mut World, key: (usize, usize)) {
  on_mouse_layer(world, key);
  world.tap(1, 1);
  world.tap(1, 1);
  world.run(300 * MS);
}

/// Out of one computer and into the next.
fn moved(world: &mut World) {
  world.boards[DONGLE].chip.borrow_mut().set_plug(false);
  world.boards[DONGLE].power(false);
  world.run(1000 * MS);
  world.boards[DONGLE].power(true);
  world.plug(DONGLE);
  world.run(8000 * MS);
}

#[test]
fn from_device_to_device() {
  let (mut world, _) = corne::keyboard();
  assert_eq!(opens(&mut world), PHONE);
  // The iPad, sideways: once by hand, then the thumb.
  use_grid(&mut world, Z);
  assert_eq!(opens(&mut world), PAD_SIDEWAYS);
  world.run(3000 * MS);
  // A remote desktop app in front, for a while, and back.
  for _ in 0..4 {
    here(&mut world, 2);
    world.run(2000 * MS);
  }
  assert_eq!(opens(&mut world), GRID_APP);
  here(&mut world, 3);
  assert_eq!(opens(&mut world), PAD_SIDEWAYS);
  // It ends without a word.
  here(&mut world, 2);
  world.run(3000 * MS);
  assert_eq!(opens(&mut world), GRID_APP);
  world.run(5000 * MS);
  assert_eq!(opens(&mut world), PAD_SIDEWAYS);
  // To the Mac, and back to the iPad.
  moved(&mut world);
  assert_eq!(opens(&mut world), PAD_SIDEWAYS);
  here(&mut world, 1);
  assert_eq!(opens(&mut world), GRID_APP);
  use_grid(&mut world, F);
  world.run(20_000 * MS);
  assert_eq!(opens(&mut world), GRID_APP);
  moved(&mut world);
  assert_eq!(opens(&mut world), PAD_SIDEWAYS);
  // The iPhone: once by hand.
  use_grid(&mut world, F);
  world.run(3000 * MS);
  moved(&mut world);
  assert_eq!(opens(&mut world), PHONE);
  assert_eq!(world.problems(), Vec::<String>::new());
}

/// W: the grid app of the Mac; X: any computer; until the keyboard moves.
#[test]
fn by_hand() {
  let (mut world, _) = corne::keyboard();
  on_mouse_layer(&mut world, W);
  world.run(300 * MS);
  let all = world.typed();
  assert!(all.iter().all(|r| r.1 == [0; 8]), "typed {all:?}");
  assert_eq!(opens(&mut world), GRID_APP);
  on_mouse_layer(&mut world, X);
  world.run(9000 * MS);
  assert_eq!(opens(&mut world), DESK);
  moved(&mut world);
  assert_eq!(opens(&mut world), PHONE);
  // The radio strength is on the same byte of the flash.
  for key in [(2, 5), Z] {
    on_mouse_layer(&mut world, key);
    world.run(12_000 * MS);
  }
  moved(&mut world);
  assert_eq!(opens(&mut world), PAD_SIDEWAYS);
  assert_eq!(world.problems(), Vec::<String>::new());
}
