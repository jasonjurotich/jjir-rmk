//! Long runs, restarts, unpairing and USB sleep.

use boardsim::corne::{self, DONGLE, LEFT, RIGHT, lossy};
use boardsim::{MS, World, firmware};

const NONE: Vec<String> = vec![];

/// The watchdog must not bite a board that only waits.
#[test]
fn alone_for_three_minutes() {
  for (name, file) in [("half", "left"), ("dongle", "dongle")] {
    let mut world = World::new();
    world.add(name, file);
    world.run(180_000 * MS);
    let used = world.boards[0].chip.borrow().used_so_far();
    let crystal = 100.0 * used.crystal as f64 / world.now as f64;
    println!("{name}: {} frames, crystal {crystal:.2} %", world.frames);
    assert_eq!(world.problems(), NONE);
  }
}

#[test]
fn four_minutes_of_use_with_bad_air() {
  let (mut world, _) = corne::keyboard();
  world.air = Box::new(lossy(15));
  let mut wrong = 0;
  for n in 0..1200_u64 {
    let col = 5 + (n % 2) as usize;
    world.key(1, col, true);
    world.run(60 * MS);
    world.key(1, col, false);
    world.run(140 * MS);
    let keys: Vec<u8> = world.typed().iter().map(|(_, r)| r[2]).collect();
    if keys != [5 + col as u8, 0] {
      println!("{n}: {keys:?}");
      wrong += 1;
    }
  }
  assert_eq!(wrong, 0);
  assert_eq!(world.problems(), NONE);
}

#[test]
fn unpair_and_pair_again() {
  let (mut world, _) = corne::keyboard();
  let old = world.boards[LEFT].chip.borrow().secrets().to_vec();
  let files = ["unpair-dongle", "unpair-half", "unpair-half"];
  for (i, file) in files.iter().enumerate() {
    world.boards[i].flash(&firmware(file));
  }
  world.run(1000 * MS);
  for (i, file) in ["dongle", "left", "right"].iter().enumerate() {
    let board = &mut world.boards[i];
    assert!(board.in_bootloader, "{}", board.name);
    assert!(board.chip.borrow().secrets().iter().all(|b| *b == 0xFF));
    assert_eq!(board.restarts.last().unwrap().1, "software");
    board.restarts.clear();
    board.chip.borrow_mut().set_plug(false);
    board.flash(&firmware(file));
  }
  world.plug(DONGLE);
  let again = world.wait(20_000 * MS, |w| (0..3).all(|i| w.paired(i)));
  println!("paired again after {:?} ms", again.map(|t| t / MS));
  assert!(again.is_some());
  assert_ne!(world.boards[LEFT].chip.borrow().secrets(), old);
  world.run(3000 * MS);
  world.taken(DONGLE);
  world.tap(1, 5);
  assert_eq!(world.typed().len(), 2);
  assert_eq!(world.problems(), NONE);
}

/// New firmware over the old one keeps the pairing.
#[test]
fn an_update_keeps_the_pair() {
  let (mut world, _) = corne::keyboard();
  let old = world.boards[RIGHT].chip.borrow().secrets().to_vec();
  world.boards[RIGHT].flash(&firmware("right"));
  world.run(6000 * MS);
  world.taken(DONGLE);
  world.tap(1, 6);
  assert_eq!(world.typed().len(), 2);
  assert_eq!(world.boards[RIGHT].chip.borrow().secrets(), old);
  assert_eq!(world.problems(), NONE);
}

/// What the halves use while nobody types, for the battery estimate.
#[test]
fn quiet_use() {
  let (mut world, _) = corne::keyboard();
  let use_of = |w: &World| w.boards[LEFT].chip.borrow().used_so_far();
  for typing in [false, true] {
    let (before, start) = (use_of(&world), world.now);
    for _ in 0..60 {
      if typing {
        for _ in 0..5 {
          world.tap(1, 5);
          world.run(120 * MS);
        }
      } else {
        world.run(1000 * MS);
      }
    }
    let (after, time) = (use_of(&world), (world.now - start) as f64);
    let part = |a: u64, b: u64| (a - b) as f64 / time;
    // Data sheet at 3 V with the converter on: processor 3.3 mA, crystal
    // 0.25 mA, receiver 6 mA, sender at 0 dBm 4.8 mA; asleep 3 uA.
    let average = 3300.0 * part(after.processor, before.processor)
      + 250.0 * part(after.crystal, before.crystal)
      + 6000.0 * part(after.receiving, before.receiving)
      + 4800.0 * part(after.sending, before.sending)
      + 3.0;
    println!("left half, typing {typing}: chip alone {average:.0} uA");
    assert!(average < if typing { 320.0 } else { 30.0 });
  }
  assert_eq!(world.problems(), NONE);
}

/// A key wakes the sleeping computer.
#[test]
fn a_key_wakes_the_computer() {
  let (mut world, _) = corne::keyboard();
  // The computer allows it, then sleeps.
  let allow = [0, 3, 1, 0, 0, 0, 0, 0];
  assert!(world.control(DONGLE, allow, &[]).is_some());
  let chip = |w: &World| w.boards[DONGLE].chip.clone();
  chip(&world).borrow_mut().usb_suspend(true);
  world.run(5000 * MS);
  assert!(!chip(&world).borrow().usb.woken);
  world.key(1, 5, true);
  let woken = world.wait(500 * MS, |w| chip(w).borrow().usb.woken);
  println!("asked to wake up after {:?} ms", woken.map(|t| t / MS));
  assert!(woken.is_some());
  world.run(20 * MS);
  chip(&world).borrow_mut().usb_suspend(false);
  world.key(1, 5, false);
  world.run(200 * MS);
  world.taken(DONGLE);
  world.tap(1, 6);
  let keys: Vec<u8> = world.typed().iter().map(|(_, r)| r[2]).collect();
  assert_eq!(keys, [11, 0]);
  assert_eq!(world.problems(), NONE);
}
