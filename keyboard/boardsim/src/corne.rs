//! The keyboard: two halves and the dongle in a computer.

use crate::chip::Pin;
use crate::computer::Device;
use crate::{MS, World};

pub const DONGLE: usize = 0;
pub const LEFT: usize = 1;
pub const RIGHT: usize = 2;

const ROWS: [Pin; 4] = [(0, 22), (0, 24), (1, 0), (0, 11)];
const COLS: [Pin; 6] = [(0, 31), (0, 29), (0, 2), (1, 15), (1, 13), (1, 11)];

/// Starts all three and waits until both halves are connected.
pub fn keyboard() -> (World, Device) {
  let mut world = World::new();
  world.add("dongle", "dongle");
  world.add("left", "left");
  world.run(40 * MS);
  world.add("right", "right");
  let device = world.plug(DONGLE);
  let paired = world.wait(20_000 * MS, |w| (0..3).all(|i| w.paired(i)));
  assert!(paired.is_some(), "not paired: {:?}", world.problems());
  world.run(3000 * MS);
  world.taken(DONGLE);
  (world, device)
}

impl World {
  /// The board has stored a secret.
  pub fn paired(&self, i: usize) -> bool {
    let chip = self.boards[i].chip.borrow();
    chip.secrets().iter().filter(|b| **b != 0xFF).count() > 32
  }

  /// `col` counts over both halves, 0 to 11, as in the keymap.
  pub fn key(&mut self, row: usize, col: usize, down: bool) {
    let (half, pin) = if col < 6 {
      (LEFT, col)
    } else {
      (RIGHT, 11 - col)
    };
    let mut chip = self.boards[half].chip.borrow_mut();
    if down {
      chip.press(ROWS[row], COLS[pin]);
    } else {
      chip.release(ROWS[row], COLS[pin]);
    }
  }

  pub fn tap(&mut self, row: usize, col: usize) {
    self.key(row, col, true);
    self.run(40 * MS);
    self.key(row, col, false);
    self.run(40 * MS);
  }
}

/// What the computer sees of the keyboard: the keys that are down.
pub type Report = (u64, [u8; 8]);

impl World {
  /// Keyboard reports since the last call.
  pub fn typed(&mut self) -> Vec<Report> {
    let all = self.taken(DONGLE).into_iter();
    let keys = all.filter(|(_, ep, _)| *ep == 1);
    keys
      .filter_map(|(at, _, data)| Some((at, *data.first_chunk()?)))
      .collect()
  }

  /// Sends a MIDI message with the status bytes 0x7D 0x5A `kind`, and returns
  /// the answer without its frame.
  pub fn ask(&mut self, kind: u8) -> Vec<u8> {
    self.taken(DONGLE);
    self.give(DONGLE, 2, &[4, 0xF0, 0x7D, 0x5A, 6, kind, 0xF7, 0]);
    self.run(50 * MS);
    let mut answer = vec![];
    for (_, ep, data) in self.taken(DONGLE) {
      for packet in data.chunks(4).filter(|_| ep == 3) {
        let n = match packet[0] & 15 {
          4 | 7 => 3,
          6 => 2,
          5 => 1,
          _ => 0,
        };
        answer.extend(&packet[1..=n]);
      }
    }
    assert_eq!(answer[..4], [0xF0, 0x7D, 0x5A, kind + 1], "{answer:x?}");
    assert_eq!(answer.pop(), Some(0xF7));
    answer.split_off(4)
  }
}

/// A radio channel that loses this part of the frames, in percent, and
/// damages half as many.
pub fn lossy(
  percent: u64,
) -> impl FnMut(&crate::chip::Frame, u64) -> crate::Fate {
  move |_, random| match random % 200 {
    r if r < 2 * percent => crate::Fate::Lost,
    r if r < 3 * percent => crate::Fate::Damaged,
    _ => crate::Fate::Intact,
  }
}
