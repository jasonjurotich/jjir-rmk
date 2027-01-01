//! Two letters put the pointer of an iPhone or iPad on a cell and click: first
//! the column, then the row. Nothing can draw over other apps
//! there: pictures of the cells are in `maps/`.
//!
//! The device is chosen by the key that opens the grid, so there is no mode to
//! forget. Nobody sees an open grid, so the pointer shows it: at the top in the
//! middle it waits for the column, at the top of a column for the row. The blue
//! light of the XIAO is on as long as it is open, and it closes by itself.

use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Instant, with_deadline};
use rmk::event::{
  ActionEvent, EventSubscriber, KeyboardEvent, SubscribableEvent,
};
use rmk::keymap::KeyMap;
use rmk::types::action::{Action, KeyAction};

use crate::desk::{Desk, HOLDS, Hold, Press, TOP, middle};
use crate::host;
use crate::keymap::{MEDIA, SHOT, SHOT_AT, SHOT_HERE, SWITCH_AT, switch_to};
use crate::place::{self, Where};
use crate::pointer::{self, Act, Button, FULL, Place};

/// The layer with the letters.
pub const LAYER: u8 = 10;
/// The same for a computer, where some of them do more when held.
pub const DESK_LAYER: u8 = 11;
/// Without a key for this long, the letters type again.
const FORGET: Duration = Duration::from_secs(8);
/// The first of the numbers that no other key has (`midi::Key::code`,
/// `Strength`); below 128, where the MIDI notes begin.
const CODE: u8 = 86;
/// Writing on the flash stops the processor for up to 0.1 s.
const BEFORE_SAVING: Duration = Duration::from_millis(1500);
/// a to z, comma, dot.
const LETTERS: u8 = 28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
  Phone,
  PhoneSideways,
  Pad,
  PadSideways,
  /// Any computer; see `desk`.
  Desk,
}

impl Device {
  const ALL: [Self; 5] = [
    Self::Phone,
    Self::PhoneSideways,
    Self::Pad,
    Self::PadSideways,
    Self::Desk,
  ];

  /// Columns and rows, as in `maps/`.
  const fn size(self) -> (u8, u8) {
    match self {
      Self::Phone => (12, 26),
      Self::PhoneSideways => (26, 12),
      Self::Pad | Self::PadSideways | Self::Desk => (28, 28),
    }
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
  Letter(u8),
  Open(Device),
  /// Whether the pointer shows the way: on or off, for every device.
  Signs,
  /// The thumb is for the grid app of the Mac, wherever the keyboard is.
  Mac,
  Close,
  /// Takes the first letter back.
  Back,
  /// This time only go there.
  NoClick,
  Enter,
  /// What it is, its place tells (`desk::HOLDS`).
  Hold,
  /// A picture.
  Shot,
}

impl Key {
  pub const fn action(self) -> Action {
    let n = match self {
      Self::Letter(n) => n,
      Self::Open(device) => LETTERS + device as u8,
      Self::Close => LETTERS + 5,
      Self::Back => LETTERS + 6,
      Self::NoClick => LETTERS + 7,
      Self::Signs => LETTERS + 8,
      Self::Mac => LETTERS + 9,
      Self::Enter => LETTERS + 10,
      Self::Hold => LETTERS + 11,
      Self::Shot => LETTERS + 12,
    };
    Action::User(CODE + n)
  }

  pub const fn letter(c: u8) -> KeyAction {
    KeyAction::Single(Self::Letter(c - b'a').action())
  }

  pub fn from_code(code: u8) -> Option<Self> {
    let n = code.checked_sub(CODE)?;
    Some(match n.checked_sub(LETTERS) {
      None => Self::Letter(n),
      Some(n @ 0..=4) => Self::Open(Device::ALL[usize::from(n)]),
      Some(5) => Self::Close,
      Some(6) => Self::Back,
      Some(7) => Self::NoClick,
      Some(8) => Self::Signs,
      Some(9) => Self::Mac,
      Some(10) => Self::Enter,
      Some(11) => Self::Hold,
      Some(12) => Self::Shot,
      _ => return None,
    })
  }
}

/// Where to go, 0 to `FULL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Jump {
  pub x: u16,
  pub y: u16,
  pub click: bool,
}

impl From<Jump> for Act {
  fn from(Jump { x, y, click }: Jump) -> Self {
    let at = Place { x, y };
    if click {
      Self::Click(at, Button::Left, 1)
    } else {
      Self::Go(at)
    }
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Open {
  device: Device,
  column: Option<u8>,
  click: bool,
}

impl Open {
  /// Where the pointer waits for the next letter.
  fn sign(&self) -> Jump {
    let (columns, _) = self.device.size();
    Jump {
      x: self
        .column
        .map_or(FULL / 2, |n| middle(n.into(), columns.into())),
      y: TOP,
      click: false,
    }
  }
}

#[derive(Debug, Default)]
pub struct Grid {
  open: Option<Open>,
  /// The pointer does not show the way.
  pub quiet: bool,
}

impl Grid {
  pub fn is_open(&self) -> bool {
    self.open.is_some()
  }

  pub fn close(&mut self) {
    self.open = None;
  }

  /// Where the pointer goes now.
  pub fn press(&mut self, key: Key) -> Option<Jump> {
    if key == Key::Signs {
      self.quiet = !self.quiet;
      // The answer: up is on, down is off.
      return Some(Jump {
        x: FULL / 2,
        y: if self.quiet { FULL - TOP } else { TOP },
        click: false,
      });
    }
    let quiet = self.quiet;
    let sign = |open: &Open| (!quiet).then(|| open.sign());
    if let Key::Open(device) = key {
      let open = Open {
        device,
        column: None,
        click: true,
      };
      self.open = Some(open);
      return sign(&open);
    }
    let open = self.open.as_mut()?;
    let (columns, rows) = open.device.size();
    match (key, open.column) {
      (Key::Letter(n), None) if n < columns => {
        open.column = Some(n);
        return sign(open);
      }
      (Key::Letter(n), Some(column)) if n < rows => {
        let jump = Jump {
          x: middle(column.into(), columns.into()),
          y: middle(n.into(), rows.into()),
          click: open.click,
        };
        self.close();
        return Some(jump);
      }
      // A letter that this device does not have.
      (Key::Letter(_) | Key::Open(_) | Key::Signs, _) => {}
      (Key::Back, _) => {
        open.column = None;
        return sign(open);
      }
      (Key::NoClick, _) => open.click = !open.click,
      (Key::Close | Key::Mac, _) => self.close(),
      (Key::Enter | Key::Hold | Key::Shot, _) => {}
    }
    None
  }
}

/// Both kinds of grid; only one of them is open.
struct Grids {
  touch: Grid,
  desk: Desk,
}

impl Grids {
  fn is_open(&self) -> bool {
    self.touch.is_open() || self.desk.is_open()
  }

  fn close(&mut self) {
    self.touch.close();
    self.desk.close();
  }

  fn press(&mut self, key: Key) -> Option<Act> {
    let press = match key {
      Key::Open(Device::Desk) => Some(Press::Mouse),
      Key::Shot => Some(Press::Shot),
      _ if !self.desk.is_open() => None,
      Key::Letter(n) => Some(Press::Letter(n)),
      Key::Enter => Some(Press::Enter),
      Key::NoClick => Some(Press::Space),
      Key::Back => Some(Press::Back),
      Key::Close => Some(Press::Close),
      Key::Open(_) | Key::Signs | Key::Mac | Key::Hold => None,
    };
    if let Some(press) = press {
      self.touch.close();
      return self.desk.press(press);
    }
    self.desk.close();
    let jump = self.touch.press(key);
    self.desk.quiet = self.touch.quiet;
    jump.map(Act::from)
  }

  /// A key that means something else while it is held.
  fn hold(&mut self, event: &ActionEvent) -> bool {
    let KeyboardEvent { pressed, source } = event.keyboard_event;
    // The pinky may be down since before the grid was open.
    if event.action == Action::LayerOn(MEDIA) {
      self.desk.hold(Hold::Media, pressed);
      return true;
    }
    if event.action != Key::Hold.action() {
      return false;
    }
    let mut holds = HOLDS.iter();
    let at = |(row, col): (u8, u8)| KeyboardEvent::key(row, col, true).source;
    if let Some((_, hold)) = holds.find(|(place, _)| at(*place) == source) {
      self.desk.hold(*hold, pressed);
    }
    true
  }
}

fn letters(keymap: &KeyMap<'_>, layer: Option<u8>) {
  for each in [LAYER, DESK_LAYER] {
    if layer == Some(each) {
      keymap.activate_layer(each);
    } else {
      keymap.deactivate_layer(each);
    }
  }
}

/// The choices on the flash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved {
  /// The pointer does not show the way.
  pub quiet: bool,
  /// The last grid of an iPhone or iPad.
  pub touch: Device,
}

impl Saved {
  /// Its bits in the setting; the others are not ours.
  pub const MASK: u8 = 0xE0;

  pub fn from_bits(bits: u8) -> Self {
    Self {
      quiet: bits & 0x80 != 0,
      touch: Device::ALL[usize::from(bits >> 5 & 3)],
    }
  }

  pub fn bits(self) -> u8 {
    u8::from(self.quiet) << 7 | (self.touch as u8 & 3) << 5
  }
}

fn change(keymap: &KeyMap<'_>, at: (u8, u8), layer: u8, becomes: KeyAction) {
  let place = KeyboardEvent::key(at.0, at.1, true).source;
  keymap.set_action_at(place, layer.into(), becomes);
}

/// `light`: on while it is open. `save` changes the choices on the flash.
pub async fn run(
  keymap: &KeyMap<'_>,
  mut saved: Saved,
  mut light: impl FnMut(bool),
  mut save: impl FnMut(Saved),
) {
  let mut grid = Grids {
    touch: Grid {
      open: None,
      quiet: saved.quiet,
    },
    desk: Desk::new(saved.quiet),
  };
  let mut place = Where::new(saved.touch);
  // What the keymap says: the grid app.
  let mut thumb = None;
  let mut until = Instant::MAX;
  // Must never wait for anything else: RMK waits for it with every key.
  let mut actions = ActionEvent::subscriber();
  loop {
    place.look(Instant::now());
    let opens = place.opens(host::now());
    if opens != thumb {
      thumb = opens;
      place::set_thumb(opens);
      change(keymap, SWITCH_AT, 0, switch_to(opens));
      // Right pinky + F: for the grid app, or here.
      let desk = opens == Some(Device::Desk);
      change(keymap, SHOT_AT, MEDIA, if desk { SHOT_HERE } else { SHOT });
    }
    let next = select(actions.next_event(), place::news());
    let event = match with_deadline(until.min(place.until()), next).await {
      Ok(Either::First(event)) => event,
      Ok(Either::Second(news)) => {
        place.hear(news, Instant::now());
        continue;
      }
      Err(_) if Instant::now() < until => continue,
      Err(_) => {
        let wanted = Saved {
          quiet: grid.touch.quiet,
          touch: place.touch(),
        };
        if wanted != saved {
          saved = wanted;
          save(saved);
        }
        grid.close();
        light(false);
        letters(keymap, None);
        until = Instant::MAX;
        continue;
      }
    };
    if grid.hold(&event) {
      continue;
    }
    let Action::User(code) = event.action else {
      continue;
    };
    let Some(key) = Key::from_code(code) else {
      continue;
    };
    if !event.keyboard_event.pressed {
      continue;
    }
    if let Some(act) = grid.press(key) {
      pointer::go(act);
    }
    place.key(key);
    light(grid.is_open());
    if grid.is_open() {
      let desk = grid.desk.is_open();
      letters(keymap, Some(if desk { DESK_LAYER } else { LAYER }));
      until = Instant::now() + FORGET;
    } else {
      letters(keymap, None);
      let same =
        grid.touch.quiet == saved.quiet && place.touch() == saved.touch;
      until = if same {
        Instant::MAX
      } else {
        Instant::now() + BEFORE_SAVING
      };
    }
  }
}
