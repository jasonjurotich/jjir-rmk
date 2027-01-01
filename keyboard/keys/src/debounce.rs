//! ZMK's times: a press counts after 1 ms, a release after 5 ms. RMK's own
//! debouncer has one time for both.

use embassy_time::{Duration, Instant};
use rmk::debounce::{DebounceState, DebouncerTrait, KeyState};

const PRESS: Duration = Duration::from_millis(1);
const RELEASE: Duration = Duration::from_millis(5);

pub struct Debouncer<const R: usize, const C: usize> {
  /// Since when each key reads differently from its accepted state.
  since: [[Option<Instant>; R]; C],
}

impl<const R: usize, const C: usize> Default for Debouncer<R, C> {
  fn default() -> Self {
    Self {
      since: [[None; R]; C],
    }
  }
}

impl<const R: usize, const C: usize> DebouncerTrait<R, C> for Debouncer<R, C> {
  fn detect_change_with_debounce(
    &mut self,
    row: usize,
    col: usize,
    active: bool,
    state: &KeyState,
  ) -> DebounceState {
    let since = &mut self.since[col][row];
    if state.pressed == active {
      *since = None;
      return DebounceState::Ignored;
    }
    let started = *since.get_or_insert_with(Instant::now);
    if started.elapsed() >= if active { PRESS } else { RELEASE } {
      *since = None;
      DebounceState::Debounced
    } else {
      DebounceState::InProgress
    }
  }
}
