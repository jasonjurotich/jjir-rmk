//! Draws `KEYS.md` from the keymap itself, so that it is never out of date:
//! the test fails until the file shows the keys as they are.
//!
//!     KEYS_MD=write cargo test keys_md

use std::format;
use std::string::{String, ToString};
use std::vec::Vec;

use rmk::types::action::{Action, KeyAction};

use super::label::{action, label};
use crate::LAYERS;
use crate::keymap::KEYMAP;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../KEYS.md");
const TOP: &str = include_str!("sheet_top.md");
const END: &str = include_str!("sheet_end.md");

pub const NAMES: [&str; LAYERS] = [
  "Base",
  "Numbers",
  "Navigation",
  "Mouse",
  "Media",
  "Symbols",
  "Selection",
  "MIDI notes",
  "Octave and transpose",
  "Chords",
  "Pointer grid (iPhone, iPad)",
  "Pointer grid (any computer)",
];

/// The thumbs as the hands find them: this board's are wired the other way
/// round.
const THUMBS: [(usize, &str); 6] = [
  (5, "left outer thumb"),
  (4, "left middle thumb"),
  (3, "left inner thumb"),
  (8, "right inner thumb"),
  (7, "right middle thumb"),
  (6, "right outer thumb"),
];

type At = (usize, usize);

/// Every key, in the order of the drawing.
fn places() -> impl Iterator<Item = At> {
  let fingers = (0..3).flat_map(|row| (1..=10).map(move |col| (row, col)));
  fingers.chain(THUMBS.iter().map(|(col, _)| (3, *col)))
}

fn key(layer: usize, (row, col): At) -> KeyAction {
  KEYMAP[layer][row][col]
}

/// What is printed on it.
fn name(at: At) -> String {
  if at.0 == 3 {
    let thumb = THUMBS.iter().find(|t| t.0 == at.1);
    return thumb.expect("a thumb").1.to_string();
  }
  match key(0, at) {
    KeyAction::TapHold(tap, ..) | KeyAction::Single(tap) => action(tap),
    other => panic!("{other:?}"),
  }
}

/// Held on the base layer it leads here.
fn leads(at: At, layer: usize) -> bool {
  matches!(key(0, at),
    KeyAction::TapHold(_, Action::LayerOn(l), _) if usize::from(l) == layer)
}

fn free(layer: usize, at: At) -> bool {
  let own = !matches!(key(layer, at), KeyAction::No | KeyAction::Transparent);
  !own && !leads(at, layer)
}

fn cell(layer: usize, at: At) -> String {
  match key(layer, at) {
    KeyAction::No | KeyAction::Transparent if leads(at, layer) => "▼".into(),
    KeyAction::Transparent => "·".into(),
    KeyAction::No => "–".into(),
    own => label(own),
  }
}

/// With the letter that is printed on the key.
fn lettered(layer: usize, at: At) -> String {
  let cell = cell(layer, at);
  if layer == 0 {
    return cell;
  }
  format!("{}: {cell}", name(at))
}

fn ways(layer: usize) -> String {
  let mut all = Vec::new();
  let held: Vec<_> = places().filter(|p| leads(*p, layer)).map(name).collect();
  if !held.is_empty() {
    all.push(format!("hold **{}**", held.join("** or **")));
  }
  for from in (0..LAYERS).filter(|l| *l != layer) {
    for at in places() {
      let own = match key(from, at) {
        KeyAction::Single(a) | KeyAction::TapHold(a, ..) => a,
        _ => continue,
      };
      if let Action::LayerToggle(l) | Action::LayerToggleOnly(l) = own
        && usize::from(l) == layer
      {
        let on = NAMES[from];
        all.push(format!("tap **{}** on layer {from} ({on})", name(at)));
      }
    }
  }
  match layer {
    10 => "**F**, **V**, **A** or **Z** on layer 3 (Mouse)".into(),
    11 => "**X** on layer 3 (Mouse)".into(),
    _ => all.join("; "),
  }
}

fn table(layer: usize) -> String {
  let mut rows = Vec::new();
  for row in 0..3 {
    let mut cells: Vec<_> =
      (1..=10).map(|col| lettered(layer, (row, col))).collect();
    cells.insert(5, String::new());
    rows.push(cells);
  }
  let mut thumbs: Vec<_> =
    THUMBS.iter().map(|t| cell(layer, (3, t.0))).collect();
  thumbs.insert(3, String::new());
  let edge = [String::new(), String::new()];
  rows.push([&edge[..], &thumbs, &edge].concat());

  let head = [
    "pinky", "ring", "middle", "index", "index", "", "index", "index",
    "middle", "ring", "pinky",
  ];
  let head = head.map(String::from).to_vec();
  let width = |c: &String| c.chars().count();
  let all = || rows.iter().chain([&head]);
  let wide: Vec<_> = (0..11)
    .map(|c| all().map(|r| width(&r[c])).max().unwrap().max(3))
    .collect();
  let line = |cells: &[String]| {
    let mut out = String::from("|");
    for (c, wide) in cells.iter().zip(&wide) {
      out += &format!(" {c:wide$} |");
    }
    out + "\n"
  };
  let rule: Vec<_> = wide.iter().map(|w| "-".repeat(*w)).collect();
  let body: String = rows.iter().map(|r| line(r)).collect();
  line(&head) + &line(&rule) + &body
}

fn unused(layer: usize) -> String {
  let open = |part: fn(&At) -> bool| {
    let all = places().filter(part).filter(|p| free(layer, *p));
    let all: Vec<_> = all.map(name).collect();
    (!all.is_empty()).then(|| all.join(" "))
  };
  let left = open(|p| p.0 < 3 && p.1 <= 5).map(|k| format!("left {k}"));
  let right = open(|p| p.0 < 3 && p.1 > 5).map(|k| format!("right {k}"));
  let thumbs = places().filter(|p| p.0 == 3 && free(layer, *p));
  let thumbs: Vec<_> = thumbs.map(name).collect();
  let thumbs = (!thumbs.is_empty()).then(|| thumbs.join(", "));
  let all: Vec<_> = [left, right, thumbs].into_iter().flatten().collect();
  if all.is_empty() {
    return "none".into();
  }
  all.join("; ")
}

fn sheet() -> String {
  let mut out = String::from(TOP);
  out +=
    "\n| Layer | Name | How to get there | Free keys |\n|---|---|---|---|\n";
  for (layer, title) in NAMES.iter().enumerate() {
    let count = places().filter(|p| free(layer, *p)).count();
    let way = if layer == 0 {
      "always there".into()
    } else {
      ways(layer)
    };
    out += &format!("| {layer} | {title} | {way} | {count} |\n");
  }
  for (layer, title) in NAMES.iter().enumerate() {
    out += &format!("\n## Layer {layer}: {title}\n\n");
    if layer > 0 {
      out += &format!("Get there: {}.\n\n", ways(layer));
    }
    out += &table(layer);
    out += &format!("\nFree: {}.\n", unused(layer));
  }
  out + "\n" + END
}

#[test]
fn keys_md_shows_the_keys_as_they_are() {
  let now = sheet();
  if std::env::var_os("KEYS_MD").is_some() {
    std::fs::write(FILE, &now).expect("KEYS.md");
  }
  let saved = std::fs::read_to_string(FILE).unwrap_or_default();
  assert!(saved == now, "run: KEYS_MD=write cargo test keys_md");
}
