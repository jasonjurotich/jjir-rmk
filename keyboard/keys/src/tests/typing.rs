//! What typing does.

use super::play::*;

const Q: Pos = (0, 1);
const W: Pos = (0, 2);
const E: Pos = (0, 3);
const R: Pos = (0, 4);
const S: Pos = (1, 2);
const D: Pos = (1, 3);
const F: Pos = (1, 4);
const J: Pos = (1, 7);
const U: Pos = (0, 7);
const EMPTY: &str = "mods 00 keys []";

fn holds(l: &str, mods: &str, keys: &str) -> bool {
  l == std::format!("mods {mods} keys [{keys}]")
}

#[test]
fn plain_and_tap_keys() {
  let log = play(async |_| {
    tap(Q).await;
    tap(E).await;
  });
  let l = lines(&log);
  assert!(holds(l[0], "00", "14") && l[1] == EMPTY, "{l:?}");
  assert!(holds(l[2], "00", "08") && l[3] == EMPTY, "{l:?}");
  assert_eq!(l.len(), 4);
}

/// Fast typing over tap/hold keys never becomes a shift or a layer.
#[test]
fn rolling_over_tap_hold_keys_types_letters() {
  let log = play(async |_| {
    for (a, b) in [(E, R), (D, J), (S, U), (F, W)] {
      press(a).await;
      ms(60).await;
      press(b).await;
      ms(60).await;
      release(a).await;
      ms(40).await;
      release(b).await;
      ms(250).await;
    }
  });
  let l = lines(&log);
  assert!(l.iter().all(|l| l.starts_with("mods 00")), "{l:?}");
  let mut typed = std::vec![];
  let mut before = std::string::String::new();
  for line in &l {
    let keys = &line[14..line.len() - 1];
    for key in keys.split(", ").filter(|k| !k.is_empty()) {
      if !before.contains(key) {
        typed.push(std::string::String::from(key));
      }
    }
    before = keys.into();
  }
  assert_eq!(typed, ["08", "15", "07", "0d", "16", "18", "09", "1a"]);
}

#[test]
fn holding_gives_shift_after_200_ms() {
  let log = play(async |_| {
    press(E).await;
    ms(250).await;
    tap(Q).await;
    release(E).await;
  });
  let l = lines(&log);
  assert!(holds(l[0], "02", ""), "{l:?}");
  assert!((198..=205).contains(&log[0].0), "after {} ms", log[0].0);
  assert!(holds(l[1], "02", "14") && holds(l[2], "02", ""), "{l:?}");
  assert_eq!(l[3], EMPTY);
}

/// Tap, then hold: the letter repeats instead of the shift.
#[test]
fn tap_then_hold_repeats_the_letter() {
  let log = play(async |_| {
    press(E).await;
    ms(30).await;
    release(E).await;
    ms(50).await;
    press(E).await;
    ms(500).await;
    release(E).await;
  });
  let l = lines(&log);
  assert_eq!(l.len(), 4, "{l:?}");
  assert!(holds(l[2], "00", "08"), "{l:?}");
  assert!(log[3].0 - log[2].0 >= 450);
}

#[test]
fn number_layer_while_held() {
  let log = play(async |_| {
    press(D).await;
    ms(210).await;
    tap(J).await;
    release(D).await;
    ms(20).await;
    tap(Q).await;
  });
  let l = lines(&log);
  assert!(holds(l[0], "00", "21"), "4: {l:?}");
  assert!(holds(l[2], "00", "14"), "q again: {l:?}");
}

/// The mouse layer starts when its thumb goes DOWN, as on ZMK.
#[test]
fn mouse_layer_buttons_and_movement() {
  let log = play(async |_| {
    press(thumb(3)).await;
    ms(10).await;
    for at in [U, (0, 8)] {
      tap(at).await;
    }
    release(thumb(3)).await;
    press((1, 6)).await;
    ms(300).await;
    release((1, 6)).await;
    ms(20).await;
    press((2, 8)).await;
    ms(100).await;
    release((2, 8)).await;
    ms(20).await;
    tap(thumb(3)).await;
    tap(Q).await;
  });
  let l = lines(&log);
  let buttons: std::vec::Vec<_> = l[..4].iter().step_by(2).collect();
  let want = ["01", "02"];
  for (got, want) in buttons.iter().zip(want) {
    assert_eq!(**got, std::format!("mouse {want} 0 0 0 0"), "{l:?}");
  }
  let count = |what: &str| l.iter().filter(|l| **l == what).count();
  assert!(count("mouse 00 -1 0 0 0") > 10, "moves left: {l:?}");
  assert!(count("mouse 00 0 0 1 0") >= 3, "scrolls up: {l:?}");
  assert!(holds(l[l.len() - 2], "00", "14"), "base layer again: {l:?}");
}

async fn to_notes() {
  press(D).await;
  ms(210).await;
  tap(Q).await;
  release(D).await;
  ms(20).await;
}

#[test]
fn notes_chords_and_the_way_back() {
  let log = play(async |_| {
    to_notes().await;
    tap((1, 1)).await;
    // Alone, the left outer thumb leaves; the pair is "panic".
    press(thumb(2)).await;
    press(thumb(3)).await;
    ms(30).await;
    release(thumb(2)).await;
    release(thumb(3)).await;
    ms(100).await;
    tap((1, 2)).await;
    tap(thumb(3)).await;
    ms(100).await;
    tap((1, 2)).await;
    tap(thumb(3)).await;
    ms(100).await;
    tap((1, 1)).await;
    tap(thumb(2)).await;
    ms(100).await;
    tap(Q).await;
  });
  assert_eq!(
    lines(&log),
    [
      "midi Some(Note(60)) true",
      "midi Some(Note(60)) false",
      "midi Some(Panic) true",
      "midi Some(Panic) false",
      "midi Some(Note(62)) true",
      "midi Some(Note(62)) false",
      "midi Some(Transpose(0)) true",
      "midi Some(Transpose(0)) false",
      "midi Some(Root(0)) true",
      "midi Some(Root(0)) false",
      "mods 00 keys [14]",
      EMPTY,
    ]
  );
}

#[test]
fn thumb_pairs_on_the_notes_layer() {
  let log = play(async |_| {
    to_notes().await;
    press(thumb(4)).await;
    ms(10).await;
    press(thumb(5)).await;
    ms(20).await;
    release(thumb(4)).await;
    release(thumb(5)).await;
    ms(100).await;
    tap((1, 3)).await;
    tap(thumb(4)).await;
    ms(100).await;
    press(thumb(0)).await;
    press(thumb(1)).await;
    ms(20).await;
    release(thumb(0)).await;
    release(thumb(1)).await;
    ms(100).await;
    tap(Q).await;
  });
  assert_eq!(
    lines(&log),
    [
      "midi Some(Transpose(1)) true",
      "midi Some(Transpose(1)) false",
      "mods 00 keys [14]",
      EMPTY,
    ]
  );
}

/// Alt stays held over the four digits, and no step is faster than ZMK's.
#[test]
fn a_macro_types_with_alt() {
  let log = play(async |_| {
    tap(thumb(3)).await;
    tap((0, 10)).await;
    ms(300).await;
  });
  let l = lines(&log);
  assert_eq!(
    l,
    [
      "mods 04 keys []",
      "mods 04 keys [62]",
      "mods 04 keys []",
      "mods 04 keys [5b]",
      "mods 04 keys []",
      "mods 04 keys [62]",
      "mods 04 keys []",
      "mods 04 keys [59]",
      "mods 04 keys []",
      EMPTY,
    ]
  );
  let gaps: std::vec::Vec<_> =
    log.windows(2).map(|w| w[1].0 - w[0].0).collect();
  assert!(gaps.iter().all(|g| (9..=14).contains(g)), "{gaps:?}");
}

#[test]
fn the_switcher_thumb() {
  let log = play(async |_| {
    tap(thumb(1)).await;
    ms(200).await;
    press(thumb(1)).await;
    ms(200).await;
    tap(Q).await;
    release(thumb(1)).await;
  });
  assert_eq!(
    lines(&log),
    [
      "mods 01 keys []",
      "mods 09 keys []",
      "mods 09 keys [2b]",
      "mods 09 keys []",
      "mods 01 keys []",
      EMPTY,
      "mods 08 keys []",
      "mods 08 keys [14]",
      "mods 08 keys []",
      EMPTY,
    ]
  );
}
