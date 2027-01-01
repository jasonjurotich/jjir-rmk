//! The layers: `KEYS.md` draws them. They come from my ZMK keyboard.
//!
//! Not on ZMK: on the mouse layer the radio strength on T, G and B, and the
//! pointer grid: F iPhone, V iPhone sideways, A iPad, Z iPad sideways; layer 10
//! are its letters. R: whether the pointer shows the way. X: the grid
//! for any computer (`desk`), with its letters on layer 11. W: the thumb
//! and F on the media layer are for the grid app of the Mac, until the keyboard moves (`place`). On the navigation layer S, D, G: on an
//! iPad the app to the left, all apps, the app to the right. L on the symbol
//! layer is `}`, C is only C, and O held is the selection layer, like W. ZMK
//! has its chat box keys on R, F and V.
//! Left out: layer 10 of ZMK (Bluetooth and output keys, there is no Bluetooth) with
//! its key on the left inner thumb, and the empty layers 11 to 15.

use rmk::types::action::{Action, KeyAction};
use rmk::types::keycode::{HidKeyCode, KeyCode};
use rmk::types::modifier::ModifierCombination as Mods;

use crate::behavior::{NORMAL, SWITCHER};
use crate::grid::{self, Device};
use crate::strength::Strength;
use crate::{COLS, LAYERS, ROWS};
use midi::Key;
use midi::chord::Type;

const BASE: u8 = 0;
const NUM: u8 = 1;
const NAV: u8 = 2;
const MOUSE: u8 = 3;
pub const MEDIA: u8 = 4;
const SYM: u8 = 5;
const SEL: u8 = 6;
pub const NOTES: u8 = 7;
const TRANSPOSE: u8 = 8;
pub const CHORD: u8 = 9;

const LCTL: Mods = Mods::LCTRL;
const LSFT: Mods = Mods::LSHIFT;
const LALT: Mods = Mods::LALT;
const LGUI: Mods = Mods::LGUI;
const SHIFT_GUI: Mods = LSFT.with_left_gui(true);
const SHIFT_ALT: Mods = LSFT.with_left_alt(true);
const CTRL_SHIFT: Mods = LCTL.with_left_shift(true);
const CTRL_GUI: Mods = LCTL.with_left_gui(true);

const fn act(action: Action) -> KeyAction {
  KeyAction::Single(action)
}
const fn plain(key: HidKeyCode) -> Action {
  Action::Key(KeyCode::Hid(key))
}
/// Tap for a key, hold for a layer.
const fn lt(layer: u8, key: HidKeyCode) -> KeyAction {
  KeyAction::TapHold(plain(key), Action::LayerOn(layer), NORMAL)
}
/// Tap for a key, hold for a modifier.
const fn mt(mods: Mods, key: HidKeyCode) -> KeyAction {
  KeyAction::TapHold(plain(key), Action::Modifier(mods), NORMAL)
}
/// Goes to a layer and leaves all others.
pub const fn to(layer: u8) -> KeyAction {
  act(Action::LayerToggleOnly(layer))
}
const fn toggle(layer: u8) -> KeyAction {
  act(Action::LayerToggle(layer))
}
const fn play(index: u8) -> KeyAction {
  act(Action::TriggerMacro(index))
}
pub const fn midi(key: Key) -> KeyAction {
  act(Action::User(key.code()))
}
const fn note(n: u8) -> KeyAction {
  midi(Key::Note(n))
}
const fn root(n: u8) -> KeyAction {
  midi(Key::Root(n))
}
const fn chord(kind: Type) -> KeyAction {
  midi(Key::Type(kind))
}
const fn trns(n: i8) -> KeyAction {
  midi(Key::Transpose(n))
}
const fn oct(n: i8) -> KeyAction {
  midi(Key::Octave(n))
}

/// The left middle thumb. Tap: Ctrl+Cmd+Tab, a grid app on the Mac. Hold: Cmd.
pub const SWITCH: KeyAction = switch(Action::TriggerMacro(8));
/// Where it is: row and column on layer 0.
pub const SWITCH_AT: (u8, u8) = (3, 4);
/// What it is where the keyboard is now (`place`).
pub const fn switch_to(opens: Option<Device>) -> KeyAction {
  match opens {
    None => SWITCH,
    Some(device) => switch(open(device)),
  }
}
const fn switch(tap: Action) -> KeyAction {
  KeyAction::TapHold(tap, Action::Modifier(LGUI), SWITCHER)
}

/// Opens the pointer grid.
const fn open(device: Device) -> Action {
  grid::Key::Open(device).action()
}
/// Held they do what they do on the base layer, as before.
pub(crate) const PAD: KeyAction =
  KeyAction::TapHold(open(Device::Pad), Action::LayerOn(MEDIA), NORMAL);
pub(crate) const PAD_SIDEWAYS: KeyAction =
  KeyAction::TapHold(open(Device::PadSideways), Action::Modifier(LCTL), NORMAL);
/// Right pinky + F, for the grid app: a picture of an area.
pub const SHOT: KeyAction = play(14);
/// Where it is on that layer.
pub const SHOT_AT: (u8, u8) = (1, 4);
/// What it becomes once the grid for a computer was opened.
pub const SHOT_HERE: KeyAction = act(grid::Key::Shot.action());
pub(crate) const DESK: KeyAction =
  KeyAction::TapHold(open(Device::Desk), Action::LayerOn(NAV), NORMAL);
/// The thumb and `SHOT` are for the grid app again. Held: as on the base layer.
pub(crate) const MAC: KeyAction =
  KeyAction::TapHold(grid::Key::Mac.action(), Action::LayerOn(SEL), NORMAL);
/// The app beside this one, on an iPad: Globe and an arrow.
pub(crate) const APP_LEFT: KeyAction = play(16);
pub(crate) const APP_RIGHT: KeyAction = play(17);
/// All open apps.
pub(crate) const APPS: KeyAction = play(18);
const CLOSE: KeyAction = act(grid::Key::Close.action());

const ____: KeyAction = KeyAction::Transparent;
const XXXX: KeyAction = KeyAction::No;

macro_rules! k {
  ($key:ident) => {
    act(plain(HidKeyCode::$key))
  };
  ($mods:expr, $key:ident) => {
    act(Action::KeyWithModifier(HidKeyCode::$key, $mods))
  };
}

/// `}`: ZMK and the Vial layout have a second `]` there instead.
pub(crate) const CURLY: KeyAction = k!(LSFT, RightBracket);

macro_rules! g {
  ($letter:literal) => {
    grid::Key::letter($letter)
  };
}

/// In the grid for a computer: held it means something else.
macro_rules! h {
  ($letter:literal) => {
    held(grid::Key::Letter($letter - b'a'))
  };
}
const fn held(key: grid::Key) -> KeyAction {
  KeyAction::TapHold(key.action(), grid::Key::Hold.action(), NORMAL)
}

/// Ten keys per row and three thumb keys per side, as seen from above.
macro_rules! layer {
  (
    $([$($key:expr),* $(,)?])*
    / [$a:expr, $b:expr, $c:expr, $d:expr, $e:expr, $f:expr]
  ) => {
    [
      $([XXXX, $($key),*, XXXX],)*
      [XXXX, XXXX, XXXX, $a, $b, $c, $d, $e, $f, XXXX, XXXX, XXXX],
    ]
  };
}

#[rustfmt::skip]
pub const KEYMAP: [[[KeyAction; 2 * COLS]; ROWS]; LAYERS] = {
  use HidKeyCode as H;
  use Type::*;
  [
    // 0 base
    layer!(
      [k!(Q), lt(SEL, H::W), mt(LSFT, H::E), k!(R), k!(T),
       k!(Y), k!(U), mt(LSFT, H::I), lt(SEL, H::O), k!(P)]
      [lt(MEDIA, H::A), lt(MOUSE, H::S), lt(NUM, H::D), lt(SYM, H::F), k!(G),
       k!(H), lt(SYM, H::J), lt(NUM, H::K), lt(MOUSE, H::L), lt(MEDIA, H::Enter)]
      [mt(LCTL, H::Z), lt(NAV, H::X), k!(C), mt(LALT, H::V), k!(B),
       k!(N), mt(LALT, H::M), mt(Mods::RCTRL, H::Comma), lt(NAV, H::Dot), mt(Mods::RGUI, H::Backspace)]
      / [XXXX, SWITCH, mt(LGUI, H::Escape), toggle(MOUSE), mt(Mods::RSHIFT, H::Space), XXXX]
    ),
    // 1 numbers
    layer!(
      [toggle(NOTES), k!(F7), k!(F8), k!(F9), k!(F10),
       k!(Backslash), k!(Kc7), k!(Kc8), k!(Kc9), k!(KpMinus)]
      [k!(F10), k!(F4), k!(F5), k!(F6), k!(F11),
       k!(KpAsterisk), k!(Kc4), k!(Kc5), k!(Kc6), k!(KpPlus)]
      [toggle(CHORD), k!(F1), k!(F2), k!(F3), k!(F12),
       k!(Dot), k!(Kc1), k!(Kc2), k!(Kc3), k!(Backspace)]
      / [XXXX, ____, ____, k!(LSFT, Semicolon), k!(Kc0), XXXX]
    ),
    // 2 navigation
    layer!(
      [____, ____, ____, ____, ____,
       k!(SHIFT_GUI, N), k!(BrightnessDown), k!(BrightnessUp), k!(LGUI, LeftBracket), k!(LGUI, RightBracket)]
      [____, APP_LEFT, APPS, XXXX, APP_RIGHT,
       k!(LCTL, Left), k!(CTRL_SHIFT, Tab), k!(LCTL, Up), k!(LCTL, Right), k!(LCTL, Tab)]
      [____, ____, ____, ____, ____,
       k!(End), k!(PageDown), k!(PageUp), k!(Home), k!(Delete)]
      / [XXXX, ____, ____, ____, ____, XXXX]
    ),
    // 3 mouse
    layer!(
      [play(5), MAC, play(12), act(grid::Key::Signs.action()), Strength::Strong.key(),
       play(9), k!(MouseBtn1), k!(MouseBtn2), play(2), play(1)]
      [PAD, ____, play(10), act(open(Device::Phone)), Strength::Normal.key(),
       k!(MouseLeft), k!(MouseDown), k!(MouseUp), k!(MouseRight), k!(Enter)]
      [PAD_SIDEWAYS, DESK, play(11), act(open(Device::PhoneSideways)), Strength::Low.key(),
       k!(MouseWheelLeft), k!(MouseWheelDown), k!(MouseWheelUp), k!(MouseWheelRight), play(3)]
      / [XXXX, ____, ____, ____, k!(MouseBtn1), XXXX]
    ),
    // 4 media
    layer!(
      [____, ____, ____, ____, ____,
       k!(MediaRewind), k!(MediaFastForward), k!(AudioVolDown), k!(AudioVolUp), k!(MediaPlayPause)]
      [____, k!(LALT, Up), ____, SHOT, k!(LALT, Down),
       k!(Left), k!(Down), k!(Up), k!(Right), k!(Tab)]
      [____, ____, ____, play(15), ____,
       play(6), play(7), k!(CTRL_GUI, Q), k!(SHIFT_GUI, Kc4), k!(Slash)]
      / [XXXX, ____, ____, k!(SHIFT_GUI, Kc3), k!(SHIFT_GUI, Kc5), XXXX]
    ),
    // 5 symbols
    layer!(
      [k!(LSFT, Kc1), k!(LSFT, Kc2), k!(LSFT, Kc3), k!(LSFT, Kc4), k!(LSFT, Kc5),
       k!(Slash), k!(LSFT, Kc7), k!(LSFT, Kc9), k!(LSFT, Kc0), k!(LSFT, Minus)]
      [k!(Tab), k!(Grave), k!(LSFT, Comma), k!(LSFT, Dot), k!(KpEqual),
       k!(LeftBracket), k!(RightBracket), k!(LSFT, LeftBracket), CURLY, k!(LSFT, Quote)]
      [k!(Semicolon), k!(LSFT, Grave), k!(LSFT, Kc6), k!(LSFT, Backslash), ____,
       k!(Semicolon), k!(LSFT, Semicolon), play(4), k!(LSFT, Slash), k!(Quote)]
      / [XXXX, ____, ____, ____, k!(CapsLock), XXXX]
    ),
    // 6 selection
    layer!(
      [____, ____, ____, ____, ____,
       k!(SHIFT_GUI, Left), k!(SHIFT_GUI, Down), k!(SHIFT_GUI, Up), k!(SHIFT_GUI, Right), play(12)]
      [____, ____, ____, ____, ____,
       k!(LSFT, Left), k!(LSFT, Down), k!(LSFT, Up), k!(LSFT, Right), play(10)]
      [____, ____, ____, ____, ____,
       k!(SHIFT_ALT, Left), k!(SHIFT_ALT, Down), k!(SHIFT_ALT, Up), k!(SHIFT_ALT, Right), play(11)]
      / [XXXX, ____, ____, ____, ____, XXXX]
    ),
    // 7 MIDI notes
    layer!(
      [note(72), note(74), note(69), note(71), note(76),
       note(84), note(86), note(81), note(83), note(88)]
      [note(60), note(62), note(64), note(65), note(67),
       note(72), note(74), note(76), note(77), note(79)]
      [note(61), note(63), note(70), note(66), note(68),
       note(73), note(75), note(82), note(78), note(80)]
      / [note(55), note(57), to(BASE), to(TRANSPOSE), note(89), note(91)]
    ),
    // 8 octave and transpose
    layer!(
      [trns(-6), trns(-5), trns(-4), trns(-3), trns(-2),
       ____, ____, ____, ____, ____]
      [trns(-1), trns(0), trns(1), trns(2), trns(3),
       ____, ____, ____, ____, ____]
      [trns(4), trns(5), oct(1), oct(2), oct(3),
       ____, ____, ____, ____, ____]
      / [oct(0), oct(-1), to(BASE), to(CHORD), to(NOTES), XXXX]
    ),
    // 9 chords: roots left, chord types right
    layer!(
      [root(12), root(13), root(9), root(11), root(14),
       chord(Bass), chord(Bass3), chord(Maj7), chord(Dim), chord(Aug)]
      [root(0), root(2), root(4), root(5), root(7),
       chord(Bass4), chord(Bass5), chord(Seventh), chord(Min), chord(Add9)]
      [root(1), root(3), root(10), root(6), root(8),
       chord(Bass7), chord(Bass9), chord(Sixth), chord(Flat5), chord(Sus4)]
      / [XXXX, XXXX, to(BASE), to(TRANSPOSE), chord(Flat9), chord(Sus2)]
    ),
    // 10 pointer grid: Enter and the other thumbs close it, Backspace takes the
    // first letter back, Space = go there without a click
    layer!(
      [g!(b'q'), g!(b'w'), g!(b'e'), g!(b'r'), g!(b't'),
       g!(b'y'), g!(b'u'), g!(b'i'), g!(b'o'), g!(b'p')]
      [g!(b'a'), g!(b's'), g!(b'd'), g!(b'f'), g!(b'g'),
       g!(b'h'), g!(b'j'), g!(b'k'), g!(b'l'), CLOSE]
      [g!(b'z'), g!(b'x'), g!(b'c'), g!(b'v'), g!(b'b'),
       g!(b'n'), g!(b'm'), act(grid::Key::Letter(26).action()),
       act(grid::Key::Letter(27).action()), act(grid::Key::Back.action())]
      / [XXXX, CLOSE, CLOSE, CLOSE, act(grid::Key::NoClick.action()), XXXX]
    ),
    // 11 the same for any computer; held as on the base layer
    layer!(
      [g!(b'q'), g!(b'w'), h!(b'e'), g!(b'r'), g!(b't'),
       g!(b'y'), g!(b'u'), h!(b'i'), g!(b'o'), g!(b'p')]
      [h!(b'a'), g!(b's'), h!(b'd'), h!(b'f'), g!(b'g'),
       g!(b'h'), h!(b'j'), h!(b'k'), g!(b'l'), held(grid::Key::Enter)]
      [h!(b'z'), g!(b'x'), g!(b'c'), h!(b'v'), g!(b'b'),
       g!(b'n'), h!(b'm'), held(grid::Key::Letter(26)),
       act(grid::Key::Letter(27).action()), held(grid::Key::Back)]
      / [XXXX, held(grid::Key::Close), held(grid::Key::Close), CLOSE,
         held(grid::Key::NoClick), XXXX]
    ),
  ]
};
