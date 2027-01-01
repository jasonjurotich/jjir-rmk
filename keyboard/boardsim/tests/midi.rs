//! Notes, battery levels and the test pair, with the real programs.

use boardsim::corne::{self, DONGLE, LEFT, RIGHT};
use boardsim::{MS, World};

const NONE: Vec<String> = vec![];

fn notes(world: &mut World) -> Vec<(u64, [u8; 3])> {
  let mut all = vec![];
  for (at, ep, data) in world.taken(DONGLE) {
    assert!(ep == 3, "typed on the computer: {data:x?}");
    let packets = data.chunks(4).filter(|p| p[1] != 0);
    all.extend(packets.map(|p| (at, [p[1], p[2], p[3]])));
  }
  all
}

#[test]
fn notes_and_status() {
  let (mut world, _) = corne::keyboard();
  world.boards[LEFT].chip.borrow_mut().millivolts = 3700;
  // Hold D for the number layer, then the key that turns notes on.
  world.key(1, 3, true);
  world.run(400 * MS);
  world.tap(0, 1);
  world.key(1, 3, false);
  world.run(100 * MS);
  world.taken(DONGLE);
  for col in [2, 3, 8] {
    world.tap(1, col);
  }
  world.run(50 * MS);
  let played = notes(&mut world);
  println!("{played:x?}");
  assert_eq!(played.len(), 6);
  for pair in played.chunks(2) {
    assert_eq!((pair[0].1[0], pair[1].1[1]), (0x90, pair[0].1[1]));
    assert!(pair[0].1[2] > 0);
    assert!(pair[1].1[0] == 0x80 || pair[1].1[2] == 0);
  }

  world.run(61_000 * MS);
  let state = world.ask(1);
  println!("halves: {state:?}");
  assert_eq!(
    (state[0], state[1], state[2], state[4], state[5]),
    (2, 1, 1, 2, 1)
  );
  // 3.7 and 3.9 V on our curve.
  assert_eq!((state[3], state[6]), (12, 63), "levels");

  let stack = world.ask(5);
  let number = |b: &[u8]| b.iter().fold(0, |all, b| all << 7 | u32::from(*b));
  let (used, size) = (number(&stack[..3]), number(&stack[3..6]));
  let seen = size - world.boards[DONGLE].stack_left;
  println!("stack: the dongle says {used} of {size}, the board saw {seen}");
  assert!(used <= size / 2 && used >= seen - 300);
  for i in [LEFT, RIGHT] {
    assert!(world.boards[i].stack_left > 60_000);
  }
  assert_eq!(world.problems(), NONE);
}

/// The two boards of the first real test, exactly as they will run there.
#[test]
fn test_pair_plays_by_itself() {
  let mut world = World::new();
  world.add("dongle", "test-dongle");
  world.add("player", "test-half-that-plays");
  let device = world.plug(DONGLE);
  assert_eq!(device.names[..2], ["JJIR", "Corne TEST"]);
  world.run(10_000 * MS);
  notes(&mut world);
  world.run(9_000 * MS);
  let played = notes(&mut world);
  let on: Vec<_> = played
    .iter()
    .filter(|n| n.1[0] == 0x90 && n.1[2] > 0)
    .collect();
  let gaps = on.windows(2).map(|w| w[1].0 - w[0].0);
  let (short, long) = (gaps.clone().min(), gaps.max());
  println!(
    "{} notes, gaps {:?} to {:?} us",
    on.len(),
    short.map(|g| g / 64),
    long.map(|g| g / 64)
  );
  let first: Vec<u8> = on[..15].iter().map(|n| n.1[1]).collect();
  println!("{first:?}");
  for (i, note) in on.iter().enumerate() {
    assert_eq!(note.1[1], first[i % 15], "note {i}");
  }
  assert!((88..=91).contains(&on.len()));
  assert!(long.unwrap() < 115 * MS && short.unwrap() > 85 * MS);
  assert_eq!(world.problems(), NONE);
}
