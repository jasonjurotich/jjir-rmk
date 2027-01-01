//! The pointer grid for any computer: X on the mouse
//! layer.

use boardsim::computer::System;
use boardsim::corne::{self, DONGLE};
use boardsim::{MS, World};

const NONE: Vec<String> = vec![];
const L: (usize, usize) = (1, 9);
const X: (usize, usize) = (2, 2);
const F: (usize, usize) = (1, 4);
const PINKY: (usize, usize) = (1, 10);
const THUMB: (usize, usize) = (3, 4);

fn held(world: &mut World, hold: (usize, usize), taps: &[(usize, usize)]) {
  world.key(hold.0, hold.1, true);
  world.run(300 * MS);
  for tap in taps {
    world.tap(tap.0, tap.1);
  }
  world.key(hold.0, hold.1, false);
  world.run(100 * MS);
}

/// From the exact mouse: buttons and place, in 1/1120 of the screen.
type Seen = (u8, u32, u32);

/// That, and the modifiers and first keys of the keyboard.
fn all(world: &mut World) -> (Vec<Seen>, Vec<(u8, u8)>) {
  let (mut seen, mut keys) = (vec![], vec![]);
  for (_, ep, d) in world.taken(DONGLE) {
    let at = |n: usize| {
      (u32::from(u16::from_le_bytes([d[n], d[n + 1]])) * 1120 + 16383) / 32767
    };
    match ep {
      4 => seen.push((d[0], at(1), at(3))),
      1 => keys.push((d[0], d[2])),
      _ => {}
    }
  }
  (seen, keys)
}

#[test]
fn letters_click_and_hold() {
  let (mut world, _) = corne::keyboard();
  held(&mut world, L, &[X]);
  assert_eq!(all(&mut world), (vec![(0, 560, 28)], vec![]));
  // D and F do more when held; tapped they are letters. Third key: Q.
  for key in [(1, 3), F, (0, 1)] {
    world.tap(key.0, key.1);
  }
  world.run(300 * MS);
  let there = [(0, 140, 28), (0, 140, 220)];
  let click = [(0, 122, 215), (1, 122, 215), (0, 122, 215)];
  assert_eq!(all(&mut world), ([&there[..], &click].concat(), vec![]));
  // Again. A, A, then J held with Q: the number 1.
  held(&mut world, L, &[X]);
  world.tap(1, 1);
  world.tap(1, 1);
  held(&mut world, (1, 7), &[(0, 1)]);
  world.run(300 * MS);
  let (seen, keys) = all(&mut world);
  assert_eq!((seen.last(), keys), (Some(&(0, 2, 5)), vec![]));
  // E held and Enter: the right button. Then G types again.
  held(&mut world, L, &[X]);
  world.tap(1, 1);
  world.tap(1, 1);
  held(&mut world, (0, 3), &[PINKY]);
  world.tap(1, 5);
  world.run(300 * MS);
  let (seen, keys) = all(&mut world);
  assert_eq!(seen[seen.len() - 3..].iter().map(|s| s.0).max(), Some(2));
  assert_eq!(keys, [(0, 10), (0, 0)]);
  // W: right pinky + F is for the grid app again.
  held(&mut world, L, &[(0, 2)]);
  held(&mut world, PINKY, &[F]);
  world.run(500 * MS);
  let (seen, keys) = all(&mut world);
  assert_eq!(seen, []);
  assert!(keys.contains(&(0, 0x6B)) && keys.contains(&(0, 0x6D)));
  assert_eq!(world.problems(), NONE);
}

/// Each system has its own keys for a picture.
#[test]
fn pictures() {
  for (system, chord) in [
    (
      System::Mac,
      vec![(8, 0), (10, 0), (10, 0x21), (10, 0), (8, 0), (0, 0)],
    ),
    (
      System::Windows,
      vec![(8, 0), (10, 0), (10, 0x16), (10, 0), (8, 0), (0, 0)],
    ),
    (System::Linux, vec![(0, 0x46), (0, 0), (0, 0x28), (0, 0)]),
  ] {
    let (mut world, _) = corne::keyboard();
    world.system = system;
    world.boards[DONGLE].power(true);
    world.plug(DONGLE);
    world.run(8000 * MS);
    held(&mut world, L, &[X]);
    world.tap(THUMB.0, THUMB.1);
    world.run(300 * MS);
    all(&mut world);
    // Pinky down all the time: F, then B, B, C, C.
    held(&mut world, PINKY, &[F]);
    for key in [(2, 5), (2, 5), (2, 3), (2, 3)] {
      world.tap(key.0, key.1);
    }
    world.run(2500 * MS);
    let (seen, keys) = all(&mut world);
    println!("{system:?}: {keys:x?} {seen:?}");
    assert_eq!(keys, chord, "{system:?}");
    let drag: Vec<_> = seen.iter().filter(|s| s.0 == 1).collect();
    assert_eq!(drag.first(), Some(&&(1, 40, 40)));
    assert_eq!(drag.last(), Some(&&(1, 120, 120)));
    assert_eq!(seen.last(), Some(&(0, 120, 120)));
    // The same again, with the pinky down for both.
    held(&mut world, PINKY, &[F, F]);
    world.run(2500 * MS);
    let (again, keys) = all(&mut world);
    assert_eq!(keys, chord);
    assert_eq!(again.iter().filter(|s| s.0 == 1).count(), drag.len());
    assert_eq!(world.problems(), NONE);
  }
}
