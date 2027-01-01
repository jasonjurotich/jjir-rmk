//! The grid for any computer.

use crate::desk::{Desk, Hold, Press};
use crate::host::{System, told};
use crate::pointer::{Act, Button, FULL, Place};

/// On a screen of 2800 by 1120 a cell is 100 by 40, a small one 10 by 10.
fn pt(x: u32, y: u32) -> Place {
  let part = |n: u32, of: u32| (n * u32::from(FULL) / of) as u16;
  Place {
    x: part(x, 2800),
    y: part(y, 1120),
  }
}

/// `a`, `alt+q`, `sym+q` (= `!`), `num+j` (= 4), `media+h` (left).
fn run(desk: &mut Desk, keys: &str) -> Option<Act> {
  let mut last = None;
  for word in keys.split(' ') {
    let (holds, key) = word.rsplit_once('+').unwrap_or(("", word));
    let holds: std::vec::Vec<_> = holds
      .split('+')
      .filter(|h| !h.is_empty())
      .map(|h| match h {
        "shift" => Hold::Shift,
        "cmd" => Hold::Cmd,
        "ctrl" => Hold::Ctrl,
        "alt" => Hold::Alt,
        "sym" => Hold::Symbols,
        "num" => Hold::Numbers,
        "media" => Hold::Media,
        _ => panic!("{h}"),
      })
      .collect();
    holds.iter().for_each(|h| desk.hold(*h, true));
    last = desk.press(match key {
      "open" => Press::Mouse,
      "shot" => Press::Shot,
      "enter" => Press::Enter,
      "space" => Press::Space,
      "back" => Press::Back,
      "esc" => Press::Close,
      "," => Press::Letter(26),
      "." => Press::Letter(27),
      key => Press::Letter(key.as_bytes()[0] - b'a'),
    });
    holds.iter().for_each(|h| desk.hold(*h, false));
  }
  last
}

fn click(x: u32, y: u32) -> Option<Act> {
  Some(Act::Click(pt(x, y), Button::Left, 1))
}

#[test]
fn three_keys_click() {
  let mut d = Desk::new(true);
  assert_eq!(run(&mut d, "open"), None);
  assert_eq!(run(&mut d, "b"), None);
  assert_eq!(run(&mut d, "c"), Some(Act::Go(pt(150, 100))));
  assert_eq!(run(&mut d, "q"), click(105, 95));
  assert!(!d.is_open());
  assert_eq!(run(&mut d, "a"), None);
}

/// All 40, as they are printed on the keys, and what else counts as them.
#[test]
fn every_small_cell() {
  let rows = [
    "sym+q sym+w sym+e sym+r sym+t sym+y sym+u sym+i sym+o sym+p",
    "q w e r t y u i o p",
    "a s d f g h j k l sym+enter",
    "z x c v b n m , . sym+back",
    "num+m num+, num+. num+j num+k num+l num+u num+i num+o num+space",
  ];
  for (r, keys) in rows.iter().enumerate() {
    let y = 5 + 10 * (r as u32 % 4);
    for (c, key) in keys.split(' ').enumerate() {
      let mut d = Desk::new(true);
      let all = std::format!("open a a {key}");
      assert_eq!(run(&mut d, &all), click(5 + 10 * c as u32, y), "{key}");
    }
  }
  let mut d = Desk::new(true);
  assert_eq!(run(&mut d, "open a a sym+z"), click(95, 25));
  assert_eq!(run(&mut d, "open . . enter"), click(2750, 1100));
  assert_eq!(run(&mut d, "open . . space"), click(2750, 1100));
  // No columns, no rows, nothing in the cell.
  assert_eq!(run(&mut d, "open sym+q num+j a num+u a num+a"), None);
  assert!(d.is_open());
  assert_eq!(run(&mut d, "enter"), click(50, 20));
}

#[test]
fn other_buttons_and_arrows() {
  let mut d = Desk::new(true);
  let here = pt(50, 20);
  for (keys, button, times) in [
    ("shift+enter", Button::Right, 1),
    ("cmd+enter", Button::Left, 2),
    ("ctrl+enter", Button::Middle, 1),
    ("shift+space", Button::Right, 1),
  ] {
    let act = run(&mut d, &std::format!("open a a {keys}"));
    assert_eq!(act, Some(Act::Click(here, button, times)));
  }
  let Some(Act::Go(at)) = run(&mut d, "open a a media+l shift+media+j") else {
    panic!()
  };
  assert_eq!((at.x - here.x, at.y - here.y), (17, 300));
  assert_eq!(run(&mut d, "enter"), Some(Act::Click(at, Button::Left, 1)));
  // Nothing typed: where the pointer is, if the signs did not move it.
  assert_eq!(run(&mut d, "open enter"), Some(Act::Here(Button::Left, 1)));
  assert_eq!(run(&mut d, "open a enter"), None);
  let mut d = Desk::new(false);
  assert_eq!(run(&mut d, "open enter"), None);
}

#[test]
fn a_drag_presses_nothing_until_its_end_is_known() {
  let mut d = Desk::new(true);
  let from = pt(50, 20);
  assert_eq!(run(&mut d, "open a a alt+enter"), Some(Act::Go(from)));
  assert_eq!(run(&mut d, "enter"), None);
  let drag = Some(Act::Drag(from, pt(105, 15)));
  assert_eq!(run(&mut d, "b a q"), drag);
  assert_eq!(run(&mut d, "open a a alt+enter b a alt+q"), drag);
  run(&mut d, "open a a alt+enter esc");
  assert_eq!(run(&mut d, "open b a q"), click(105, 15));
}

#[test]
fn a_picture_is_four_letters() {
  let mut d = Desk::new(true);
  let area = Some(Act::Shot(pt(100, 40), pt(300, 120)));
  assert_eq!(run(&mut d, "shot b b"), None);
  assert_eq!(run(&mut d, "c c"), area);
  assert!(!d.is_open());
  assert_eq!(run(&mut d, "shot c c b b"), area);
  assert_eq!(run(&mut d, "shot d d back b b x back c c"), area);
  // Twice the key, also with the pinky still down.
  assert_eq!(run(&mut d, "shot shot"), area);
  assert_eq!(run(&mut d, "shot media+f"), area);
  assert_eq!(run(&mut d, "shot b b media+f enter"), None);
  assert_eq!(run(&mut d, "c c"), area);
  assert!(matches!(run(&mut d, "shot enter"), Some(Act::Window(_))));
  // The whole screen.
  let all = Act::Shot(pt(0, 0), Place { x: FULL, y: FULL });
  assert_eq!(run(&mut d, "shot a a . ."), Some(all));
}

#[test]
fn it_shows_the_way() {
  let mut d = Desk::new(false);
  let top = |x| {
    let y = FULL / 40;
    Some(Act::Go(Place { x, y }))
  };
  assert_eq!(run(&mut d, "open"), top(FULL / 2));
  assert_eq!(run(&mut d, "a"), top(pt(50, 0).x));
  assert_eq!(run(&mut d, "back"), top(FULL / 2));
  assert_eq!(run(&mut d, "shot a a"), Some(Act::Go(pt(50, 20))));
}

#[test]
fn systems() {
  // A real Mac.
  let mac = [
    [0x80, 6, 0, 1, 0, 0, 8, 0],
    [0x80, 6, 0, 1, 0, 0, 18, 0],
    [0x80, 6, 2, 3, 9, 4, 2, 0],
  ];
  assert_eq!(mac.iter().find_map(told), Some(System::Mac));
  let windows = [
    [0x80, 6, 0, 1, 0, 0, 64, 0],
    [0x80, 6, 0, 1, 0, 0, 18, 0],
    [0x80, 6, 0, 2, 0, 0, 255, 0],
    [0x80, 6, 0, 3, 0, 0, 255, 0],
  ];
  assert_eq!(windows.iter().find_map(told), Some(System::Windows));
  let linux = [
    [0x80, 6, 0, 1, 0, 0, 64, 0],
    [0x80, 6, 0, 2, 0, 0, 9, 0],
    [0x80, 6, 0, 2, 0, 0, 215, 0],
    [0x80, 6, 0, 3, 0, 0, 255, 0],
  ];
  assert_eq!(linux.iter().find_map(told), Some(System::Linux));
}
