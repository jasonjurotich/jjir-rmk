//! Hold keys, layers, a macro and the mouse, through all three programs.

use boardsim::corne::{self, DONGLE};
use boardsim::{MS, World};

const NONE: Vec<String> = vec![];
const THUMB: usize = 3;

/// Holds one key long enough to count as held, and taps another.
fn held(world: &mut World, hold: (usize, usize), tap: (usize, usize)) {
  world.key(hold.0, hold.1, true);
  world.run(400 * MS);
  world.tap(tap.0, tap.1);
  world.key(hold.0, hold.1, false);
  world.run(100 * MS);
}

/// Modifiers and first key of every keyboard report.
fn keys(world: &mut World) -> Vec<(u8, u8)> {
  world.typed().iter().map(|(_, r)| (r[0], r[2])).collect()
}

/// Dot held is the navigation layer: S, D and G are Globe with an arrow, for the
/// apps of an iPad.
#[test]
fn the_next_app_on_an_ipad() {
  let (mut world, _) = corne::keyboard();
  for (key, arrow) in [((1, 2), 0x50), ((1, 3), 0x52), ((1, 5), 0x4F)] {
    world.taken(DONGLE);
    held(&mut world, (2, 9), key);
    world.run(300 * MS);
    let all = world.taken(DONGLE);
    // Globe is a media key (report 3), the arrow one of the keyboard.
    let what: Vec<_> = all
      .iter()
      .filter(|m| m.1 == 1 || (m.1 == 2 && m.2[0] == 3))
      .map(|m| {
        if m.1 == 1 {
          (false, m.2[2])
        } else {
          (true, m.2[1])
        }
      })
      .collect();
    println!("{what:x?}");
    assert_eq!(what, [(true, 0x9D), (false, arrow), (false, 0), (true, 0)]);
    assert!(all.iter().any(|m| m.1 == 2 && m.2[..3] == [3, 0x9D, 2]));
  }
  assert_eq!(world.problems(), NONE);
}

/// O held is the selection layer, like W; C held is only C.
#[test]
fn o_selects_and_c_is_a_letter() {
  let (mut world, _) = corne::keyboard();
  for hold in [(0, 2), (0, 9)] {
    held(&mut world, hold, (1, 6));
    let typed = keys(&mut world);
    assert!(typed.contains(&(2, 0x50)), "{typed:x?}");
  }
  world.tap(0, 9);
  held(&mut world, (2, 3), (1, 6));
  // C and H are down together, without a layer or Shift.
  let typed = world.typed();
  let seen = |keys: [u8; 2]| {
    let mut all = typed.iter();
    all.any(|(_, r)| r[0] == 0 && r[2..4] == keys)
  };
  assert!(seen([0x12, 0]) && seen([0x06, 0x0B]), "{typed:x?}");
  assert_eq!(world.problems(), NONE);
}

/// F held is the symbol layer: K and L are the curly brackets.
#[test]
fn curly_brackets() {
  let (mut world, _) = corne::keyboard();
  for (key, code) in [((1, 8), 0x2F), ((1, 9), 0x30)] {
    held(&mut world, (1, 4), key);
    let typed = keys(&mut world);
    assert!(typed.contains(&(2, code)), "{typed:x?}");
  }
  assert_eq!(world.problems(), NONE);
}

/// Reports of the mouse, without repeats.
fn mouse(world: &mut World) -> Vec<Vec<u8>> {
  let all = world.taken(DONGLE).into_iter();
  let mut all: Vec<_> = all
    .filter(|(_, ep, _)| *ep == 2)
    .map(|(_, _, d)| d)
    .collect();
  all.dedup();
  all
}

#[test]
fn layers_modifiers_and_macro() {
  let (mut world, _) = corne::keyboard();
  // D held is the number layer: J there is 4. Two halves work together.
  held(&mut world, (1, 3), (1, 7));
  assert_eq!(keys(&mut world), [(0, 0x21), (0, 0)]);
  // E held is Shift: G comes out as a capital.
  held(&mut world, (0, 3), (1, 5));
  assert_eq!(keys(&mut world), [(2, 0), (2, 10), (2, 0), (0, 0)]);
  // The left thumb key switches programs: Ctrl+Cmd+Tab.
  // On the Mac, which says that it is one.
  world.give(DONGLE, 2, &[4, 0xF0, 0x7D, 0x5A, 7, 0x34, 1, 0xF7]);
  world.run(50 * MS);
  world.tap(THUMB, 4);
  world.run(500 * MS);
  let typed = keys(&mut world);
  println!("switch: {typed:x?}");
  assert!(typed.contains(&(9, 0x2B)));
  assert_eq!(typed.last(), Some(&(0, 0)));
  assert_eq!(world.problems(), NONE);
}

#[test]
fn mouse_layer() {
  let (mut world, _) = corne::keyboard();
  world.tap(THUMB, 6);
  world.run(100 * MS);
  world.taken(DONGLE);
  let places = [((0, 7), 1), ((0, 8), 2)];
  for ((row, col), button) in places {
    world.tap(row, col);
    world.run(50 * MS);
    let seen = mouse(&mut world);
    println!("button {button}: {seen:x?}");
    assert_eq!(seen.len(), 2);
    assert_eq!((seen[0][1], seen[1][1]), (button, 0));
  }
  world.key(1, 7, true);
  world.run(500 * MS);
  world.key(1, 7, false);
  world.run(100 * MS);
  let down: i32 = {
    let all = world.taken(DONGLE).into_iter();
    all
      .filter(|m| m.1 == 2)
      .map(|m| i32::from(i16::from_le_bytes([m.2[4], m.2[5]])))
      .sum()
  };
  println!("moved down {down}");
  assert!(down > 50);
  // The same thumb key leaves the layer: G types again.
  world.tap(THUMB, 6);
  world.run(100 * MS);
  world.taken(DONGLE);
  world.tap(1, 5);
  assert_eq!(keys(&mut world), [(0, 10), (0, 0)]);
  assert_eq!(world.problems(), NONE);
}

/// What the exact mouse sent: time in ms, buttons, and the place in thousandths
/// of the screen.
fn places(world: &mut World) -> Vec<(u64, u8, u32, u32)> {
  let all = world.taken(DONGLE).into_iter();
  all
    .filter(|m| m.1 == 4)
    .map(|(at, _, d)| {
      assert_eq!(d.len(), 6);
      let part = |n: usize| {
        let place = u32::from(u16::from_le_bytes([d[n], d[n + 1]]));
        (place * 1000 + 16383) / 32767
      };
      (at / MS, d[0], part(1), part(3))
    })
    .collect()
}

#[test]
fn pointer_grid() {
  for bad in [false, true] {
    let (mut world, device) = corne::keyboard();
    assert_eq!(device.reports.len(), 3);
    if bad {
      world.air = Box::new(corne::lossy(20));
    }
    // L held is the mouse layer: F opens the grid of the iPhone. B, C.
    held(&mut world, (1, 9), (1, 4));
    world.taken(DONGLE);
    world.tap(2, 5);
    let from = world.now / MS;
    world.tap(2, 3);
    world.run(200 * MS);
    let all = places(&mut world);
    println!("{all:?} from {from}");
    let what: Vec<_> = all.iter().map(|g| (g.1, g.2, g.3)).collect();
    // There, pressed, released: at once.
    // First the top of the column.
    let there = [(0, 125, 25), (0, 125, 96), (1, 125, 96), (0, 125, 96)];
    assert_eq!(what, there);
    assert!(all[3].0 - from < 250);
    // Closed: G types.
    world.tap(1, 5);
    assert_eq!(keys(&mut world), [(0, 10), (0, 0)]);

    // A: the iPad. Q, Space, Q: there, without a click.
    held(&mut world, (1, 9), (1, 1));
    world.taken(DONGLE);
    world.tap(0, 1);
    world.tap(THUMB, 7);
    world.tap(0, 1);
    world.run(200 * MS);
    let all = places(&mut world);
    let what: Vec<_> = all.iter().map(|g| (g.1, g.2, g.3)).collect();
    assert_eq!(what, [(0, 589, 25), (0, 589, 589)]);

    // Z: the iPad sideways, then nothing for 9 s: the letters type again.
    held(&mut world, (1, 9), (2, 1));
    world.taken(DONGLE);
    world.tap(1, 5);
    assert!(keys(&mut world).is_empty());
    world.run(9000 * MS);
    world.tap(1, 5);
    assert_eq!(keys(&mut world), [(0, 10), (0, 0)]);
    assert_eq!(world.problems(), NONE);
  }
}

/// R: the pointer shows the way or not, also after a time without power.
#[test]
fn signs_on_and_off() {
  let (mut world, _) = corne::keyboard();
  held(&mut world, (1, 9), (0, 4));
  let all = places(&mut world);
  assert_eq!(all.last().map(|g| (g.1, g.2, g.3)), Some((0, 500, 975)));
  world.run(3000 * MS);
  world.boards[DONGLE].power(true);
  world.plug(DONGLE);
  world.run(8000 * MS);
  world.taken(DONGLE);
  // The iPad: nothing moves before the second letter.
  held(&mut world, (1, 9), (1, 1));
  world.tap(0, 1);
  world.run(200 * MS);
  assert!(places(&mut world).is_empty());
  world.tap(0, 1);
  world.run(200 * MS);
  assert_eq!(places(&mut world).len(), 3);
  assert_eq!(world.problems(), NONE);
}

/// The same cell again after scrolling: the pointer moves there anew, because an
/// iPhone did nothing when it was told the same place twice.
#[test]
fn the_same_cell_after_scrolling() {
  let (mut world, _) = corne::keyboard();
  // Without signs, which would move it in between.
  held(&mut world, (1, 9), (0, 4));
  for again in [false, true] {
    held(&mut world, (1, 9), (1, 4));
    world.taken(DONGLE);
    world.tap(1, 4);
    world.tap(2, 2);
    world.run(300 * MS);
    let all = places(&mut world);
    println!("{all:?}");
    let mut what: Vec<_> = all.iter().map(|g| (g.1, g.2, g.3)).collect();
    if again {
      let (_, x, y) = what.remove(0);
      assert_eq!((x, y), (448, 894));
      assert!(all[1].0 - all[0].0 >= 20);
    }
    assert_eq!(what, [(0, 458, 904), (1, 458, 904), (0, 458, 904)]);
    // L and comma: the wheel.
    held(&mut world, (1, 9), (2, 7));
    assert!(!mouse(&mut world).is_empty(), "no scrolling");
  }
  assert_eq!(world.problems(), NONE);
}
