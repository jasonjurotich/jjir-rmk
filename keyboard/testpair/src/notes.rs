//! Are the notes of the test half right? It plays the same 15 notes in the
//! same order, one every 100 ms.

/// As the virtual boards play them (`boardsim/tests/midi.rs`).
const TUNE: [u8; 15] =
  [72, 74, 69, 71, 76, 60, 62, 64, 65, 67, 61, 63, 70, 66, 68];

#[derive(Debug, Default, PartialEq)]
pub struct Verdict {
  pub notes: usize,
  /// Places where the next note was not the right one.
  pub wrong: usize,
  /// Notes that had not ended when the next one began.
  pub stuck: usize,
  /// Pauses between notes in milliseconds: half of them, 99 %, longest.
  pub pauses: [f64; 3],
}

pub fn judge(heard: &[(u64, Vec<u8>)]) -> Verdict {
  let mut on: Vec<(u64, u8)> = vec![];
  let mut down: Vec<u8> = vec![];
  let mut stuck = 0;
  for (at, m) in heard {
    match m[..] {
      [0x90..=0x9F, note, 1..=127] => {
        on.push((*at, note));
        stuck += down.len();
        down.clear();
        down.push(note);
      }
      [0x80..=0x9F, note, _] => down.retain(|n| *n != note),
      _ => {}
    }
  }
  let place = |note| TUNE.iter().position(|n| *n == note);
  let next = |note| place(note).map(|p| TUNE[(p + 1) % TUNE.len()]);
  let wrong = on.windows(2).filter(|w| next(w[0].1) != Some(w[1].1));
  let mut pauses: Vec<f64> = on
    .windows(2)
    .map(|w| (w[1].0 - w[0].0) as f64 / 1000.0)
    .collect();
  pauses.sort_by(f64::total_cmp);
  let part = |p: usize| {
    let last = pauses.len().saturating_sub(1);
    pauses.get(last * p / 100).copied().unwrap_or_default()
  };
  Verdict {
    notes: on.len(),
    wrong: wrong.count(),
    stuck,
    pauses: [part(50), part(99), part(100)],
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn play(notes: &[u8]) -> Vec<(u64, Vec<u8>)> {
    let each = (0..).zip(notes).flat_map(|(i, n)| {
      let at = i * 100_000;
      [
        (at, vec![0x90, *n, 127]),
        (at + 40_000, vec![0x80, *n, 127]),
      ]
    });
    each.collect()
  }

  #[test]
  fn good_and_bad_tunes() {
    let twice = [TUNE, TUNE].concat();
    let good = judge(&play(&twice));
    assert_eq!((good.notes, good.wrong, good.stuck), (30, 0, 0));
    assert_eq!(good.pauses, [100.0; 3]);

    let mut one_lost = twice.clone();
    one_lost.remove(7);
    assert_eq!(judge(&play(&one_lost)).wrong, 1);
    let mut one_twice = twice.clone();
    one_twice.insert(7, twice[7]);
    assert_eq!(judge(&play(&one_twice)).wrong, 1);

    let mut held = play(&twice);
    held.remove(9);
    assert_eq!(judge(&held).stuck, 1);
  }
}
