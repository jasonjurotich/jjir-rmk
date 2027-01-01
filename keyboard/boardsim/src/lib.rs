//! Virtual boards that run the finished `.uf2` files, instruction by
//! instruction, with virtual air between them and a virtual computer.
//!
//! It is not the real chip: time per instruction is approximate, and what the
//! manual does not say is not here. What passes here can still fail on a
//! board; what fails here is worth a look before there is a board.

pub mod board;
pub mod chip;
pub mod computer;
pub mod corne;
mod missing;

use std::path::Path;

use board::Board;
pub use chip::{Fate, MS};
use chip::{Frame, SECOND, US};
use computer::System;

/// Boards see each other's frames after at most this long; the shortest frame
/// takes 288 us.
const STEP: u64 = 16 * US;

/// Decides what happens to a frame; also gets a random number.
pub type Air = Box<dyn FnMut(&Frame, u64) -> Fate>;

pub struct World {
  /// What it asks a new device.
  pub system: System,
  pub boards: Vec<Board>,
  pub now: u64,
  /// Decides how a frame arrives. It gets the frame and a random number.
  pub air: Air,
  pub frames: u64,
  random: u64,
}

impl World {
  pub fn new() -> Self {
    Self {
      system: System::Mac,
      boards: vec![],
      now: 0,
      air: Box::new(|_, _| Fate::Intact),
      frames: 0,
      random: 0x1234_5678_9ABC_DEF1,
    }
  }

  /// Puts power on a new board and returns its number.
  pub fn add(&mut self, name: &'static str, file: &str) -> usize {
    let id = 0x1000 + self.boards.len() as u32;
    self
      .boards
      .push(Board::new(name, &firmware(file), id, self.now));
    self.boards.len() - 1
  }

  pub fn run_until(&mut self, end: u64) {
    while self.now < end {
      self.now = (self.now + STEP).min(end);
      for board in &mut self.boards {
        board.run_until(self.now);
      }
      for from in 0..self.boards.len() {
        let sent =
          std::mem::take(&mut self.boards[from].chip.borrow_mut().sent);
        for frame in sent {
          self.spread(Frame { from, ..frame });
        }
      }
      if self.now % MS < STEP {
        for board in &self.boards {
          board.chip.borrow_mut().usb_poll();
        }
      }
    }
  }

  pub fn run(&mut self, time: u64) {
    self.run_until(self.now + time);
  }

  /// Runs until `done`, or gives up after `limit`.
  pub fn wait(
    &mut self,
    limit: u64,
    mut done: impl FnMut(&Self) -> bool,
  ) -> Option<u64> {
    let start = self.now;
    while !done(self) {
      if self.now - start > limit {
        return None;
      }
      self.run(MS);
    }
    Some(self.now - start)
  }

  fn spread(&mut self, mut frame: Frame) {
    self.frames += 1;
    frame.id = self.frames;
    for i in (0..self.boards.len()).filter(|i| *i != frame.from) {
      self.random ^= self.random << 13;
      self.random ^= self.random >> 7;
      self.random ^= self.random << 17;
      let fate = (self.air)(&frame, self.random);
      if self.boards[i].off || self.boards[i].chip.borrow().is_off() {
        continue;
      }
      let frame = Frame {
        fate,
        ..frame.clone()
      };
      self.boards[i].chip.borrow_mut().hear(frame);
    }
  }

  /// What a real board would suffer from in silence, and restarts.
  pub fn problems(&self) -> Vec<String> {
    let mut all = vec![];
    for board in &self.boards {
      let chip = board.chip.borrow();
      all.extend(chip.problems.iter().map(|p| format!("{}: {p}", board.name)));
      let planned = ["power", "new firmware", "woken"];
      let restarts = board.restarts.iter();
      for (at, why) in restarts.filter(|r| !planned.contains(&&*r.1)) {
        let at = *at as f64 / SECOND as f64;
        all.push(format!("{}: restart at {at:.3} s: {why}", board.name));
      }
    }
    all
  }
}

impl Default for World {
  fn default() -> Self {
    Self::new()
  }
}

/// A file that `flashfiles` made.
pub fn firmware(name: &str) -> Vec<u8> {
  let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../flash");
  let file = dir.join(name).with_extension("uf2");
  std::fs::read(&file)
    .unwrap_or_else(|e| panic!("{}: {e}; run flashfiles first", file.display()))
}
