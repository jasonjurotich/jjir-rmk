//! One half with a weak signal, as the right half of a real keyboard.

use std::vec::Vec;
use std::{eprintln, vec};

use embassy_time::{Duration, Instant, Timer};

use super::s;
use crate::sim::world::{World, simulate};

/// The signal is gone for a moment while the half types.
#[test]
fn a_short_gap_does_not_end_the_connection() {
  let mut worst = vec![];
  for gap in [150, 400, 1000, 2500] {
    let (mut drops, mut lost, mut longest) = (0, 0, 0);
    for seed in 0..10 {
      let w = World::new(seed, 2);
      simulate(
        s(200),
        w.play(async {
          w.all_on();
          w.connected(0).await;
          w.connected(1).await;
          Timer::after(s(2)).await;
          let ups = w.dongle_app[1].ups.get();
          w.air.borrow_mut().weak = (1, 100);
          w.half_app[1].send(b"key");
          Timer::after_millis(gap).await;
          w.air.borrow_mut().weak = (1, 0);
          let start = Instant::now();
          Timer::after_millis(5).await;
          longest = longest.max(w.connected(1).await.as_millis());
          Timer::after(s(6)).await;
          longest =
            longest.max(
              w.dongle_app[1].received.borrow().last().map_or(0, |r| {
                r.0.saturating_duration_since(start).as_millis()
              }),
            );
          drops += w.dongle_app[1].ups.get() - ups;
          lost += u32::from(w.dongle_app[1].bytes() != b"key");
          assert_eq!(w.dongle_app[0].ups.get(), 1, "the other half");
        }),
      );
    }
    worst.push((gap, drops, lost, longest));
  }
  eprintln!("(gap ms, drops, keys lost, back after ms) of 10: {worst:?}");
  assert!(worst.iter().all(|w| w.1 == 0 && w.2 == 0 && w.3 < 100));
}

/// Longer gaps end it; then it must be back soon after the signal.
#[test]
fn back_soon_after_a_long_gap() {
  let mut good = true;
  for gap in [5, 8, 20] {
    let mut times = Vec::new();
    for seed in 0..12 {
      let w = World::new(seed, 2);
      simulate(
        s(200),
        w.play(async {
          w.all_on();
          w.connected(0).await;
          w.connected(1).await;
          Timer::after(s(2)).await;
          w.air.borrow_mut().weak = (1, 100);
          Timer::after(s(gap)).await;
          // Not at once good again.
          w.air.borrow_mut().weak = (1, 40);
          times.push(w.connected(1).await.as_millis());
        }),
      );
    }
    times.sort_unstable();
    eprintln!("gap {gap} s: back after {times:?} ms");
    good &= times[11] < if gap < 10 { 2500 } else { 5000 };
  }
  assert!(good);
}

/// Many frames get lost for a while: no drops.
#[test]
fn a_bad_signal_for_a_while() {
  let mut good = true;
  for (percent, allowed) in [(30, 0), (50, 0), (65, 2)] {
    let mut drops = 0;
    for seed in 0..8 {
      let w = World::new(seed, 0);
      simulate(
        s(200),
        w.play(async {
          w.all_on();
          w.connected(0).await;
          w.connected(1).await;
          let ups = w.dongle_app[1].ups.get();
          w.air.borrow_mut().weak = (1, percent);
          let end = Instant::now() + Duration::from_secs(40);
          while Instant::now() < end {
            w.half_app[1].send(b"k");
            Timer::after_millis(200).await;
          }
          drops += w.dongle_app[1].ups.get() - ups;
        }),
      );
    }
    eprintln!("{percent} % lost each way: {drops} drops in 320 s");
    good &= drops <= allowed;
  }
  assert!(good);
}
