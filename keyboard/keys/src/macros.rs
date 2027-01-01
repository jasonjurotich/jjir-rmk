//! Macros M0 to M18, 10 ms between steps like ZMK. M6, M7 and M13 are free. Most hold Alt and type four
//! digits: macOS with "Unicode Hex Input" makes one character of them.

use rmk::types::action::Action;
use rmk::types::keyboard_macros::MacroOp;
use rmk::types::keycode::{HidKeyCode, KeyCode};

const fn key(key: HidKeyCode) -> Action {
  Action::Key(KeyCode::Hid(key))
}

const STEP: MacroOp = MacroOp::Delay(10);

/// Holds the first keys, taps the others, releases the last ones.
macro_rules! hold_and_tap {
  ([$($held:ident)*] $($tap:ident)* [$($free:ident)*]) => {
    &[
      $(MacroOp::Press(key(HidKeyCode::$held)), STEP,)*
      $(
        MacroOp::Press(key(HidKeyCode::$tap)), STEP,
        MacroOp::Release(key(HidKeyCode::$tap)), STEP,
      )*
      $(MacroOp::Release(key(HidKeyCode::$free)), STEP,)*
    ]
  };
}

/// The Globe key of Apple keyboards, held, and an arrow. Slower steps: the two
/// arrive on different USB interfaces.
macro_rules! globe {
  ($arrow:ident) => {
    &[
      MacroOp::Press(key(HidKeyCode::NextKeyboardLayoutSelect)),
      MacroOp::Delay(30),
      MacroOp::Press(key(HidKeyCode::$arrow)),
      MacroOp::Delay(30),
      MacroOp::Release(key(HidKeyCode::$arrow)),
      MacroOp::Delay(30),
      MacroOp::Release(key(HidKeyCode::NextKeyboardLayoutSelect)),
    ]
  };
}

pub const MACROS: &[&[MacroOp]] = &[
  hold_and_tap!([LAlt] Kp2 Kp0 Kp1 Kp3 [LAlt]),
  hold_and_tap!([LAlt] Kp0 Kp3 Kp0 Kp1 [LAlt]),
  hold_and_tap!([LAlt] Kp0 Kp3 Kp0 Kp3 [LAlt]),
  hold_and_tap!([LAlt] Kp0 Kp3 Kp0 C [LAlt]),
  hold_and_tap!([LAlt] Kp0 Kp0 B F [LAlt]),
  hold_and_tap!([LAlt] Kp0 Kp0 A Kp1 [LAlt]),
  // 6, 7: free, on N and M of the media layer. Never put a password in a public
  // copy of this file; and whoever has the dongle can read its macros back.
  &[],
  &[],
  hold_and_tap!([LCtrl LGui] Tab [LGui LCtrl]),
  hold_and_tap!([LAlt] Kp0 Kp3 Kp0 Kp0 [LAlt]),
  hold_and_tap!([LAlt] Kp0 Kp1 Kp1 Kp1 [LAlt]),
  hold_and_tap!([LAlt] Kp0 Kp1 Kp1 Kp0 [LAlt]),
  hold_and_tap!([LAlt] Kp0 Kp3 Kp0 Kp8 [LAlt]),
  &[],
  &[
    MacroOp::Press(key(HidKeyCode::F16)),
    STEP,
    MacroOp::Release(key(HidKeyCode::F16)),
    MacroOp::Delay(210),
    MacroOp::Press(key(HidKeyCode::F18)),
    STEP,
    MacroOp::Release(key(HidKeyCode::F18)),
  ],
  hold_and_tap!([LAlt LCtrl] Tab [LCtrl LAlt]),
  // 16, 17: the next app on an iPad, to either side.
  globe!(Left),
  globe!(Right),
  // 18: all its open apps.
  globe!(Up),
];
