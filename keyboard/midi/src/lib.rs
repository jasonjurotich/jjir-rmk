//! Everything MIDI that needs no hardware: the note keys, octave and
//! transpose, the chord engine, USB-MIDI packets and the battery messages.
//!
//! Ported from the C of zmk-pq-split (itself a port of the QMK Sweep), and
//! compared with it event by event.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod chord;
pub mod journal;
pub mod key;
pub mod outbox;
pub mod packet;
pub mod sysex;
#[cfg(test)]
mod tests;

pub use key::{Key, Midi};

pub const NOTE_ON: u8 = 0x90;
pub const NOTE_OFF: u8 = 0x80;
pub const VELOCITY: u8 = 127;
/// Default octave index: `Note(60)` is middle C.
pub const OCTAVE_DEFAULT: u8 = 4;
pub const OCTAVE_MAX: u8 = 9;
pub const TRANSPOSE_MAX: i8 = 6;
