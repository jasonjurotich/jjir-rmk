//! Boards start, find each other, pair and stay calm.

use boardsim::{MS, World};

const NONE: Vec<String> = vec![];

fn describe(world: &World) {
  for board in &world.boards {
    let used = board.chip.borrow().used_so_far();
    let part = |cycles: u64| 100.0 * cycles as f64 / world.now as f64;
    println!(
      "{:<7} processor {:.2} %, crystal {:.2} %, receiving {:.2} %, \
       sending {:.2} %, free stack {}",
      board.name,
      part(used.processor),
      part(used.crystal),
      part(used.receiving),
      part(used.sending),
      board.stack_left,
    );
  }
  println!("{} frames", world.frames);
}

#[test]
fn a_half_starts_and_calls() {
  let mut world = World::new();
  world.add("left", "left");
  world.run(30_000 * MS);
  describe(&world);
  assert_eq!(world.problems(), NONE);
  assert!(world.frames > 10);
}

#[test]
fn halves_and_dongle_pair() {
  let mut world = World::new();
  world.add("dongle", "dongle");
  world.run(700 * MS);
  world.add("left", "left");
  world.run(300 * MS);
  world.add("right", "right");
  let secrets = |w: &World, i: usize| {
    let chip = w.boards[i].chip.borrow();
    chip.secrets().iter().filter(|b| **b != 0xFF).count()
  };
  let paired = world.wait(20_000 * MS, |w| (0..3).all(|i| secrets(w, i) > 32));
  describe(&world);
  println!(
    "secrets on every board after {:?} ms",
    paired.map(|t| t / MS)
  );
  world.run(5000 * MS);
  describe(&world);
  assert_eq!(world.problems(), NONE);
  assert!(paired.is_some());
}
