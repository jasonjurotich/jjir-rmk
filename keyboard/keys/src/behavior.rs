//! Tap/hold times, combos and mouse speeds, as on ZMK.

use embassy_time::Duration;
use rmk::config::{
  BehaviorConfig, CombosConfig, MorsesConfig, MouseKeyConfig, TapConfig,
};
use rmk::keyboard::combo::Combo;
use rmk::types::action::KeyAction;
use rmk::types::combo::Combo as ComboConfig;
use rmk::types::morse::{MorseMode, MorseProfile};

use crate::keymap::{CHORD, NOTES, midi, to};
use crate::macros::MACROS;
use midi::Key;

/// Tap/hold keys: hold only after 200 ms, whatever else is pressed meanwhile.
/// A second press within 200 ms repeats the tap.
pub const NORMAL: u8 = 0;
/// The Ctrl+Cmd+Tab key: 175 ms, no repeat.
pub const SWITCHER: u8 = 1;

const fn tap_hold(hold_ms: u16, quick_tap_ms: u16) -> MorseProfile {
  MorseProfile::new(
    Some(false),
    Some(MorseMode::Normal),
    Some(hold_ms),
    Some(hold_ms),
  )
  .with_quick_tap_timeout_ms(Some(quick_tap_ms))
}

fn combo(layer: u8, keys: [KeyAction; 2], output: KeyAction) -> Option<Combo> {
  Some(Combo::new(ComboConfig::new(keys, output, Some(layer))))
}

pub fn config() -> BehaviorConfig {
  let mut morse = MorsesConfig {
    default_profile: tap_hold(200, 200),
    ..Default::default()
  };
  // In the order of the constants above; the list has room for 16.
  let _ = morse.profiles.push(tap_hold(200, 200));
  let _ = morse.profiles.push(tap_hold(175, 0));

  let panic = midi(Key::Panic);
  let note = |n| midi(Key::Note(n));
  BehaviorConfig {
    tap: TapConfig {
      tap_interval: 10,
      ..Default::default()
    },
    combo: CombosConfig {
      timeout: Duration::from_millis(50),
      // RMK finds the keys by what they do on that layer.
      combos: [
        combo(NOTES, [to(0), to(8)], panic),
        combo(CHORD, [to(0), to(8)], panic),
        combo(NOTES, [note(55), note(57)], to(0)),
        combo(NOTES, [note(89), note(91)], to(8)),
      ],
      ..Default::default()
    },
    morse,
    keyboard_macros: MACROS,
    // From 0 to 4000 per second in 0.6 s; scrolling 40 per second at once.
    mouse_key: MouseKeyConfig::new(0, 4000, 600, 40),
    ..Default::default()
  }
}
