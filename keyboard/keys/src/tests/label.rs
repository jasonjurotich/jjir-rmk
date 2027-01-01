//! A short name for every key of the keymap, for `sheet`.

use std::format;
use std::string::{String, ToString};

use rmk::types::action::{Action, KeyAction};
use rmk::types::keycode::{HidKeyCode, KeyCode};
use rmk::types::modifier::ModifierCombination as Mods;

use super::sheet::NAMES;
use crate::grid::{self, Device};
use crate::strength::Strength;
use midi::Key;
use midi::chord::Type;

pub fn label(key: KeyAction) -> String {
  match key {
    KeyAction::Single(a) => action(a),
    KeyAction::TapHold(tap, hold, _) if hold == grid::Key::Hold.action() => {
      action(tap)
    }
    KeyAction::TapHold(tap, hold, _) => {
      format!("{} ({})", action(tap), action(hold))
    }
    other => panic!("no name for {other:?}"),
  }
}

pub fn action(action: Action) -> String {
  match action {
    Action::Key(KeyCode::Hid(k)) => key(k),
    Action::KeyWithModifier(k, m) => match shifted(k) {
      Some(sign) if m == Mods::LSHIFT => sign.into(),
      _ => mods(m) + &key(k),
    },
    Action::Modifier(m) => mods(m),
    Action::LayerOn(l) => first_word(l).to_string(),
    Action::LayerToggle(l) => format!("{} on/off", first_word(l)),
    Action::LayerToggleOnly(l) => format!("to {}", first_word(l)),
    Action::TriggerMacro(n) => makro(n).into(),
    Action::User(code) => own(code),
    other => panic!("no name for {other:?}"),
  }
}

fn first_word(layer: u8) -> &'static str {
  match layer {
    1 => "Num",
    2 => "Nav",
    5 => "Sym",
    6 => "Select",
    7 => "MIDI",
    n => NAMES[usize::from(n)].split(' ').next().unwrap(),
  }
}

fn mods(m: Mods) -> String {
  let all = [
    (m.left_ctrl() || m.right_ctrl(), "⌃"),
    (m.left_alt() || m.right_alt(), "⌥"),
    (m.left_shift() || m.right_shift(), "⇧"),
    (m.left_gui() || m.right_gui(), "⌘"),
  ];
  all
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, sign)| *sign)
    .collect()
}

/// What Shift makes of it, on a US layout. `|` would end the cell.
fn shifted(k: HidKeyCode) -> Option<&'static str> {
  use HidKeyCode::*;
  Some(match k {
    Kc1 => "!",
    Kc2 => "@",
    Kc3 => "#",
    Kc4 => "$",
    Kc5 => "%",
    Kc6 => "^",
    Kc7 => "&",
    Kc8 => "`*`",
    Kc9 => "(",
    Kc0 => ")",
    Minus => "_",
    Comma => "<",
    Dot => ">",
    Slash => "?",
    Semicolon => ":",
    Quote => "\"",
    Grave => "~",
    LeftBracket => "{",
    RightBracket => "}",
    Backslash => "\\|",
    _ => return None,
  })
}

fn key(k: HidKeyCode) -> String {
  use HidKeyCode::*;
  let name = match k {
    Comma => ",",
    Dot => ".",
    Slash => "/",
    Semicolon => ";",
    Quote => "'",
    Grave => "backtick",
    LeftBracket => "[",
    RightBracket => "]",
    Backslash => "\\\\",
    KpMinus => "-",
    KpPlus => "+",
    KpAsterisk => "`*`",
    KpEqual => "=",
    Left => "←",
    Right => "→",
    Up => "↑",
    Down => "↓",
    Backspace => "Bksp",
    Escape => "Esc",
    BrightnessDown => "Dark",
    BrightnessUp => "Bright",
    MediaRewind => "Rewind",
    MediaFastForward => "Forward",
    AudioVolDown => "Vol -",
    AudioVolUp => "Vol +",
    MediaPlayPause => "Play",
    MouseBtn1 => "Click",
    MouseBtn2 => "Right click",
    MouseLeft => "Mouse ←",
    MouseDown => "Mouse ↓",
    MouseUp => "Mouse ↑",
    MouseRight => "Mouse →",
    MouseWheelLeft => "Scroll ←",
    MouseWheelDown => "Scroll ↓",
    MouseWheelUp => "Scroll ↑",
    MouseWheelRight => "Scroll →",
    k => {
      let name = format!("{k:?}");
      return name.strip_prefix("Kc").unwrap_or(&name).into();
    }
  };
  name.into()
}

fn makro(n: u8) -> &'static str {
  match n {
    0 => "– dash",
    1 => "´ accent",
    2 => "~ accent",
    3 => "ˇ accent",
    4 => "¿",
    5 => "¡",
    6 => "Macro 6",
    7 => "Macro 7",
    8 => "⌃⌘Tab",
    9 => "` accent",
    10 => "đ",
    11 => "Đ",
    12 => "¨ accent",
    14 => "Picture",
    15 => "⌃⌥Tab",
    16 => "iPad app ←",
    17 => "iPad app →",
    18 => "iPad all apps",
    n => panic!("no name for macro {n}"),
  }
}

/// 0 = C.
fn tone(n: u8) -> &'static str {
  let all = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
  ];
  all[usize::from(n % 12)]
}

fn own(code: u8) -> String {
  if let Some(strength) = Strength::from_code(code) {
    return format!("Radio {strength:?}").to_lowercase();
  }
  if let Some(key) = midi::Key::from_code(code) {
    return match key {
      Key::Note(n) => format!("{}{}", tone(n), n / 12 - 1),
      Key::Root(n) if n >= 12 => format!("{} high", tone(n)),
      Key::Root(n) => tone(n).into(),
      Key::Transpose(n) => format!("Half {n:+}"),
      Key::Octave(n) => format!("Octave {n}"),
      Key::Panic => "All off".into(),
      Key::Type(kind) => chord(kind),
    };
  }
  let key = grid::Key::from_code(code).expect("a key of ours");
  let name = match key {
    grid::Key::Letter(26) => ",",
    grid::Key::Letter(27) => ".",
    grid::Key::Letter(n) => return char::from(b'A' + n).to_string(),
    grid::Key::Open(Device::Phone) => "Grid iPhone",
    grid::Key::Open(Device::PhoneSideways) => "Grid iPhone sideways",
    grid::Key::Open(Device::Pad) => "Grid iPad",
    grid::Key::Open(Device::PadSideways) => "Grid iPad sideways",
    grid::Key::Open(Device::Desk) => "Grid computer",
    grid::Key::Signs => "Grid signs on/off",
    grid::Key::Mac => "Thumb: grid app",
    grid::Key::Close => "Close",
    grid::Key::Back => "Back",
    grid::Key::NoClick => "Space",
    grid::Key::Enter => "Enter",
    grid::Key::Hold | grid::Key::Shot => panic!("not on a layer"),
  };
  name.into()
}

fn chord(kind: Type) -> String {
  let name = match kind {
    Type::Min => "minor",
    Type::Seventh => "7",
    Type::Sixth => "6",
    Type::Bass => "bass",
    Type::Bass3 => "bass 3",
    Type::Bass4 => "bass 4",
    Type::Bass5 => "bass 5",
    Type::Bass7 => "bass 7",
    Type::Bass9 => "bass 9",
    other => return format!("{other:?}").to_lowercase(),
  };
  name.into()
}
