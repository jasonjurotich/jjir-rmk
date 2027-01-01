//! From the key switch to the computer, through all three real programs.

use boardsim::corne::{self, DONGLE, LEFT, lossy};
use boardsim::{MS, World};

const NONE: Vec<String> = vec![];
const G: (usize, usize) = (1, 5);

#[test]
fn keys_of_both_halves() {
  let (mut world, device) = corne::keyboard();
  assert_eq!(device.names[..2], ["JJIR", "Corne"]);
  assert!(device.names.contains(&"Corne MIDI".to_string()));
  for col in 0..12 {
    world.tap(1, col);
  }
  world.run(100 * MS);
  let typed: Vec<u8> = world.typed().iter().map(|(_, r)| r[2]).collect();
  // a s d f g h j k l Enter, each followed by its release.
  let want = [4, 0x16, 7, 9, 10, 11, 13, 14, 15, 0x28];
  assert_eq!(typed, want.map(|key| [key, 0]).concat());
  assert_eq!(world.problems(), NONE);
}

/// Times from the switch to the computer, in milliseconds, sorted.
fn delays(world: &mut World, presses: u64) -> Vec<f64> {
  let mut all = vec![];
  for n in 0..presses {
    // At odd moments of the radio's and of the computer's rhythm.
    world.run((60 + n * 7919 % 40) * MS + n * 104_729 % MS);
    let start = world.now;
    world.key(G.0, G.1, true);
    world.run(50 * MS);
    world.key(G.0, G.1, false);
    world.run(150 * MS);
    let typed = world.typed();
    assert_eq!(typed.len(), 2, "press {n}: {typed:?}");
    assert_eq!((typed[0].1[2], typed[1].1), (10, [0; 8]));
    all.push((typed[0].0 - start) as f64 / MS as f64);
  }
  all.sort_by(f64::total_cmp);
  all
}

fn show(name: &str, all: &[f64]) {
  let part = |p: usize| all[(all.len() - 1) * p / 100];
  println!(
    "{name}: half {:.1} ms, 90 % {:.1} ms, longest {:.1} ms",
    part(50),
    part(90),
    part(100)
  );
}

#[test]
fn delay_with_good_air() {
  let (mut world, _) = corne::keyboard();
  let all = delays(&mut world, 200);
  show("good air", &all);
  // Now and then both halves send at the same moment, and one repeats.
  assert!(all[all.len() / 2] < 6.0 && all[all.len() - 1] < 30.0);
  assert_eq!(world.problems(), NONE);
}

#[test]
fn delay_with_bad_air() {
  let (mut world, _) = corne::keyboard();
  world.air = Box::new(lossy(20));
  let all = delays(&mut world, 200);
  show("30 % of the frames lost", &all);
  assert!(all[all.len() / 2] < 10.0 && all[all.len() - 1] < 150.0);
  assert_eq!(world.problems(), NONE);
}

/// A half dies with a key down: the computer must not see it held for long.
#[test]
fn a_dead_half_lets_go() {
  let (mut world, _) = corne::keyboard();
  world.key(G.0, G.1, true);
  world.run(500 * MS);
  assert_eq!(world.typed().last().unwrap().1[2], 10);
  world.boards[LEFT].power(false);
  let dead = world.now;
  world.run(5000 * MS);
  let typed = world.typed();
  println!("let go after {} ms", (typed[0].0 - dead) / MS);
  assert_eq!((typed.len(), typed[0].1), (1, [0; 8]));
  assert!(typed[0].0 - dead < 4200 * MS);

  world.key(G.0, G.1, false);
  world.boards[LEFT].power(true);
  let start = world.now;
  loop {
    world.tap(G.0, G.1);
    if !world.typed().is_empty() {
      break;
    }
    assert!(world.now - start < 10_000 * MS, "does not come back");
  }
  println!("types again {} ms after power-on", (world.now - start) / MS);
  assert_eq!(world.problems(), NONE);
}

#[test]
fn the_dongle_is_unplugged_and_comes_back() {
  let (mut world, _) = corne::keyboard();
  world.boards[DONGLE].chip.borrow_mut().set_plug(false);
  world.boards[DONGLE].power(false);
  world.run(20_000 * MS);
  world.boards[DONGLE].power(true);
  world.plug(DONGLE);
  let start = world.now;
  let mut both = [false; 2];
  while both != [true; 2] {
    world.tap(1, 5);
    world.tap(1, 6);
    for (_, report) in world.typed() {
      both[0] |= report[2] == 10;
      both[1] |= report[2] == 11;
    }
    assert!(world.now - start < 15_000 * MS, "{both:?}");
  }
  println!(
    "both halves type {} ms after the plug",
    (world.now - start) / MS
  );
  assert_eq!(world.problems(), NONE);
}
