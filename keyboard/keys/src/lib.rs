//! What the keys of the Corne do. The same code runs in the dongle and in the
//! tests, which play RMK's real keyboard task on the Mac.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod battery;
pub mod behavior;
pub mod debounce;
pub mod desk;
pub mod early;
pub mod grid;
pub mod halves;
pub mod host;
pub mod journal;
pub mod keymap;
pub mod macros;
pub mod midi_port;
pub mod place;
pub mod pointer;
pub mod status;
pub mod strength;
#[cfg(test)]
mod tests;

pub const ROWS: usize = 4;
/// Per half. The outer column has no keys on this 5-column board.
pub const COLS: usize = 6;
/// Notes per layer: 0 base, 1 numbers, 2 navigation, 3 mouse, 4 media,
/// 5 symbols, 6 selection, 7 MIDI notes, 8 octave/transpose, 9 chords,
/// 10 the letters of the pointer grid, 11 the same for any computer (`desk`).
pub const LAYERS: usize = 12;
