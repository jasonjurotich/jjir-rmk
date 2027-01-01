//! The pointer grid for any computer, with nothing to install there. Nothing is
//! drawn: 28 columns and rows, 10 x 4 small cells for the third key, the
//! other buttons, drags, and pictures of an area. Pure: a key goes in, what the
//! mouse does ([`Act`]) comes out.

use crate::pointer::{Act, Button, FULL, Place};

/// Columns, and rows.
pub const CELLS: u8 = 28;
const SMALL: (u8, u8) = (10, 4);
/// The places of the small cells, as on the keyboard; the numbers are above.
const PLACES: [&[u8]; 3] = [b"qwertyuiop", b"asdfghjkl", b"zxcvbnm,."];
/// Where the pointer waits: a little below the edge.
pub const TOP: u16 = FULL / 40;
/// About one point of a screen of 1920 by 1080.
const STEP: (i32, i32) = (17, 30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
  /// a to z, comma, dot.
  Letter(u8),
  Enter,
  Space,
  Back,
  Close,
  /// Opens the grid.
  Mouse,
  /// Right pinky + F: a picture.
  Shot,
}

/// Keys that mean something else while they are held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
  Shift,
  Cmd,
  Ctrl,
  Alt,
  /// Q to P are then the numbers.
  Symbols,
  Numbers,
  Media,
}

/// The same places as on the base layer: row and column.
pub const HOLDS: [((u8, u8), Hold); 16] = [
  ((0, 3), Hold::Shift),
  ((0, 8), Hold::Shift),
  ((3, 7), Hold::Shift),
  ((1, 3), Hold::Numbers),
  ((1, 8), Hold::Numbers),
  ((1, 4), Hold::Symbols),
  ((1, 7), Hold::Symbols),
  ((1, 1), Hold::Media),
  ((1, 10), Hold::Media),
  ((2, 1), Hold::Ctrl),
  ((2, 8), Hold::Ctrl),
  ((2, 4), Hold::Alt),
  ((2, 7), Hold::Alt),
  ((2, 10), Hold::Cmd),
  ((3, 4), Hold::Cmd),
  ((3, 5), Hold::Cmd),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
  #[default]
  Closed,
  Mouse,
  Shot,
}

type Cell = (u8, u8);

#[derive(Debug)]
pub struct Desk {
  mode: Mode,
  column: Option<u8>,
  row: Option<u8>,
  /// Where the pointer was sent last.
  at: Place,
  /// Where a drag begins.
  drag: Option<Place>,
  /// The first corner of a picture.
  first: Option<Cell>,
  /// The last picture.
  last: Option<(Place, Place)>,
  /// One bit for each `Hold`.
  held: u8,
  /// The pointer does not show the way.
  pub quiet: bool,
}

impl Desk {
  pub fn new(quiet: bool) -> Self {
    Self {
      mode: Mode::Closed,
      column: None,
      row: None,
      at: Place {
        x: FULL / 2,
        y: FULL / 2,
      },
      drag: None,
      first: None,
      last: None,
      held: 0,
      quiet,
    }
  }

  pub fn is_open(&self) -> bool {
    self.mode != Mode::Closed
  }

  pub fn close(&mut self) {
    self.mode = Mode::Closed;
  }

  pub fn hold(&mut self, hold: Hold, down: bool) {
    let bit = 1 << hold as u8;
    if down {
      self.held |= bit;
    } else {
      self.held &= !bit;
    }
  }

  fn holds(&self, hold: Hold) -> bool {
    self.held & 1 << hold as u8 != 0
  }

  fn clear(&mut self) {
    self.column = None;
    self.row = None;
  }

  fn open(&mut self, mode: Mode) -> Option<Act> {
    self.clear();
    self.drag = None;
    self.first = None;
    self.mode = mode;
    self.sign()
  }

  /// The pointer shows what comes next: a column, a row, a small cell.
  fn sign(&self) -> Option<Act> {
    let x = self.column.map_or(FULL / 2, |n| middle(n.into(), 28));
    (!self.quiet).then_some(Act::Go(Place { x, y: TOP }))
  }

  pub fn press(&mut self, press: Press) -> Option<Act> {
    match press {
      Press::Mouse if self.mode == Mode::Mouse => {
        self.close();
        return None;
      }
      Press::Mouse => return self.open(Mode::Mouse),
      Press::Shot => return self.shot_key(),
      _ if !self.is_open() => return None,
      _ => {}
    }
    match press {
      Press::Close => {
        self.close();
        None
      }
      Press::Letter(n) if self.holds(Hold::Media) => self.media(n),
      Press::Back if !self.holds(Hold::Symbols) => self.back(),
      Press::Letter(n) if self.column.is_none() && !self.shifted() => {
        self.column = Some(n);
        self.sign()
      }
      Press::Letter(n) if self.row.is_none() && !self.shifted() => {
        self.row = Some(n);
        self.cell_chosen()
      }
      _ => match (self.column, self.row, self.small(press)) {
        (Some(column), Some(row), Some((c, r))) => {
          self.at = Place {
            x: middle(column as u16 * SMALL.0 as u16 + c as u16, 280),
            y: middle(row as u16 * SMALL.1 as u16 + r as u16, 112),
          };
          if self.holds(Hold::Alt) {
            self.start_drag()
          } else {
            self.act_here(Button::Left, 1)
          }
        }
        _ if self.shifted() => None,
        _ if matches!(press, Press::Enter | Press::Space) => self.enter(),
        _ => None,
      },
    }
  }

  /// Numbers and symbols are neither columns nor rows.
  fn shifted(&self) -> bool {
    self.holds(Hold::Symbols) || self.holds(Hold::Numbers)
  }

  /// With the layer of the arrows: F takes the picture, H J K L are arrows.
  fn media(&mut self, n: u8) -> Option<Act> {
    let by = if self.holds(Hold::Shift) { 10 } else { 1 };
    let (x, y) = match n + b'a' {
      b'f' => return self.shot_key(),
      b'h' => (-by, 0),
      b'j' => (0, by),
      b'k' => (0, -by),
      b'l' => (by, 0),
      _ => return None,
    };
    if self.mode != Mode::Mouse || self.row.is_none() {
      return None;
    }
    let to =
      |at: u16, by: i32| (i32::from(at) + by).clamp(0, FULL.into()) as u16;
    self.at = Place {
      x: to(self.at.x, x * STEP.0),
      y: to(self.at.y, y * STEP.1),
    };
    Some(Act::Go(self.at))
  }

  /// Column and row of the small cell that a key is for.
  fn small(&self, press: Press) -> Option<(u8, u8)> {
    let number = |digit: u8| Some(((digit + 9) % 10, 0));
    if self.holds(Hold::Numbers) {
      return match press {
        Press::Space => number(0),
        Press::Letter(26) => number(2),
        Press::Letter(27) => number(3),
        Press::Letter(n) => match n + b'a' {
          b'm' => number(1),
          b'j' => number(4),
          b'k' => number(5),
          b'l' => number(6),
          b'u' => number(7),
          b'i' => number(8),
          b'o' => number(9),
          b'n' => Some((8, 3)),
          _ => None,
        },
        _ => None,
      };
    }
    let symbols = self.holds(Hold::Symbols);
    match press {
      Press::Enter if symbols => Some((9, 2)),
      Press::Back if symbols => Some((9, 3)),
      Press::Letter(n) => {
        let c = match n {
          26 => b',',
          27 => b'.',
          n => n + b'a',
        };
        let find = |row: usize| PLACES[row].iter().position(|k| *k == c);
        let (column, row) =
          (0..3).find_map(|row| find(row).map(|column| (column, row)))?;
        match (symbols, row, c) {
          (false, ..) => Some((column as u8, row as u8 + 1)),
          (true, 0, _) => Some((column as u8, 0)),
          // `;`, the same as `"`.
          (true, _, b'z' | b'n') => Some((9, 2)),
          _ => None,
        }
      }
      _ => None,
    }
  }

  fn cell_chosen(&mut self) -> Option<Act> {
    let cell = (self.column?, self.row?);
    self.at = Place {
      x: middle(cell.0.into(), 28),
      y: middle(cell.1.into(), 28),
    };
    if self.mode == Mode::Mouse {
      return Some(Act::Go(self.at));
    }
    // For a picture two letters are a corner: no third key.
    let Some(first) = self.first else {
      self.first = Some(cell);
      self.clear();
      return (!self.quiet).then_some(Act::Go(self.at));
    };
    // Both cells are inside the picture, whichever comes first.
    let from = Place {
      x: edge(first.0.min(cell.0)),
      y: edge(first.1.min(cell.1)),
    };
    let to = Place {
      x: edge(first.0.max(cell.0) + 1),
      y: edge(first.1.max(cell.1) + 1),
    };
    self.take((from, to))
  }

  fn enter(&mut self) -> Option<Act> {
    let nothing = self.column.is_none();
    if self.mode == Mode::Shot {
      if !nothing || self.first.is_some() {
        return None;
      }
      self.close();
      return Some(Act::Window(self.at));
    }
    if self.row.is_none() {
      // Only a pointer that has not been moved is still where it was.
      if !nothing || self.drag.is_some() || !self.quiet {
        return None;
      }
      let (button, times) = self.button();
      self.close();
      return Some(Act::Here(button, times));
    }
    if self.holds(Hold::Alt) {
      return self.start_drag();
    }
    let (button, times) = self.button();
    self.act_here(button, times)
  }

  fn button(&self) -> (Button, u8) {
    if self.holds(Hold::Shift) {
      (Button::Right, 1)
    } else if self.holds(Hold::Cmd) {
      (Button::Left, 2)
    } else if self.holds(Hold::Ctrl) {
      (Button::Middle, 1)
    } else {
      (Button::Left, 1)
    }
  }

  /// A drag ends here if one was begun; else a click.
  fn act_here(&mut self, button: Button, times: u8) -> Option<Act> {
    self.close();
    Some(match self.drag.take() {
      Some(from) => Act::Drag(from, self.at),
      None => Act::Click(self.at, button, times),
    })
  }

  /// Nothing is held down until the end is known, so nothing gets stuck.
  fn start_drag(&mut self) -> Option<Act> {
    if self.drag.is_some() {
      return self.act_here(Button::Left, 1);
    }
    self.drag = Some(self.at);
    self.clear();
    Some(Act::Go(self.at))
  }

  fn shot_key(&mut self) -> Option<Act> {
    if self.mode != Mode::Shot {
      return self.open(Mode::Shot);
    }
    match (self.first, self.column, self.last) {
      // Twice with nothing typed: the same area as last time.
      (None, None, Some(last)) => self.take(last),
      _ => None,
    }
  }

  fn take(&mut self, area: (Place, Place)) -> Option<Act> {
    self.last = Some(area);
    self.close();
    Some(Act::Shot(area.0, area.1))
  }

  fn back(&mut self) -> Option<Act> {
    if self.row.take().is_none() && self.column.take().is_none() {
      self.first = None;
      self.drag = None;
    }
    self.sign()
  }
}

/// The middle of part `n` of `of`.
pub fn middle(n: u16, of: u16) -> u16 {
  let half = (2 * u32::from(n) + 1) * u32::from(FULL);
  (half / (2 * u32::from(of))) as u16
}

/// Where cell `n` begins.
fn edge(n: u8) -> u16 {
  (u32::from(n) * u32::from(FULL) / u32::from(CELLS)) as u16
}
