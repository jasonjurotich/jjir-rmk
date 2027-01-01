//! A half that goes away with keys pressed, over the real link buffers and
//! RMK's own message format.

use std::vec::Vec;

use embassy_futures::select::select;
use rmk::event::KeyboardEvent;
use seclink::wire::Wire;

use super::play::*;
use crate::halves;
use crate::status::Status;

/// A key message as the half's RMK sends it (message 0, COBS).
pub fn message(row: u8, col: u8, pressed: bool) -> Vec<u8> {
  let mut buf = [0; 64];
  let event = (0u8, KeyboardEvent::key(row, col, pressed));
  postcard::to_slice_cobs(&event, &mut buf).unwrap().to_vec()
}

/// The last keyboard report. Every MIDI key that went down must be up again
/// once no key is held; `midi_open` checks that.
fn keys(log: &Log) -> std::string::String {
  let log = log.borrow();
  let last = log.iter().rev().find(|(_, l)| l.starts_with("mods"));
  last.map(|(_, l)| l.clone()).unwrap_or_default()
}

fn midi_open(log: &Log) -> i32 {
  let count = |end| {
    let log = log.borrow();
    let midi = log.iter().filter(|(_, l)| l.starts_with("midi"));
    midi.filter(|(_, l)| l.ends_with(end)).count() as i32
  };
  count("true") - count("false")
}

#[test]
fn keys_of_a_lost_half_are_released() {
  let wires: &'static [Wire; 2] =
    std::boxed::Box::leak(std::boxed::Box::new([Wire::new(), Wire::new()]));
  let log = play(async |log| {
    let scenario = async {
      let [left, right] = wires;
      left.bring_up();
      right.bring_up();
      ms(10).await;
      // Right: P stays pressed. Left: E is held until it is shift, with Q.
      assert!(right.deliver(&message(0, 4, true)));
      ms(20).await;
      assert!(left.deliver(&message(0, 3, true)));
      ms(250).await;
      assert!(left.deliver(&message(0, 1, true)));
      ms(20).await;
      assert_eq!(keys(log), "mods 02 keys [13, 14]");
      left.bring_down();
      ms(50).await;
      assert_eq!(keys(log), "mods 00 keys [13]");
      // It comes back and works, and goes away with every key pressed.
      for _ in 0..3 {
        left.bring_up();
        ms(10).await;
        for row in 0..3 {
          for col in 1..6 {
            assert!(left.deliver(&message(row, col, true)));
          }
        }
        ms(300).await;
        left.bring_down();
        ms(300).await;
        assert_eq!(keys(log), "mods 00 keys [13]");
      }
      assert_eq!(midi_open(log), 0);
      // A key pressed in the very moment of the end does not stay either.
      left.bring_up();
      ms(10).await;
      assert!(left.deliver(&message(0, 1, true)));
      embassy_futures::yield_now().await;
      left.bring_down();
      ms(300).await;
      assert_eq!(keys(log), "mods 00 keys [13]");
      right.bring_down();
      ms(50).await;
      assert_eq!(keys(log), "mods 00 keys []");
    };
    let status = Status::new();
    let half = |i| halves::run(i, &wires[i], &status);
    let links = select(half(0), half(1));
    select(scenario, links).await;
  });
  assert!(!log.is_empty());
}
