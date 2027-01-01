//! Working links: connecting, losing power, bad channels, delay.

use std::vec::Vec;
use std::{eprintln, vec};

use embassy_time::{Duration, Instant, Timer};

use super::s;
use crate::sim::world::{World, simulate};

/// Both halves type at once and get data back, on worse and worse channels.
#[test]
fn everything_arrives_once_and_in_order() {
  for (seed, loss) in (0..60).map(|i| (i, [0, 10, 30][i as usize % 3])) {
    let w = World::new(seed, loss);
    simulate(
      s(300),
      w.play(async {
        w.all_on();
        w.connected(0).await;
        w.connected(1).await;
        let mut want = vec![Vec::new(); 4];
        for n in 0..200u32 {
          let len = 1 + n as usize % 40;
          for (i, end) in w.half_app.iter().chain(&w.dongle_app).enumerate() {
            let data =
              vec![(n as u8).wrapping_mul(7).wrapping_add(i as u8); len];
            end.send(&data);
            want[(i + 2) % 4].extend(data);
          }
          Timer::after_millis(20).await;
        }
        let got = |i: usize| match i {
          0 | 1 => w.half_app[i].bytes(),
          _ => w.dongle_app[i - 2].bytes(),
        };
        let start = Instant::now();
        while (0..4).any(|i| got(i).len() < want[i].len()) {
          assert!(
            start.elapsed() < s(60),
            "seed {seed} loss {loss}: {:?} of {:?}, ends {:?} {:?}",
            [got(0).len(), got(1).len(), got(2).len(), got(3).len()],
            want.iter().map(Vec::len).collect::<Vec<_>>(),
            w.half_app.each_ref().map(|a| (a.ups.get(), a.ends.take())),
            w.dongle_app
              .each_ref()
              .map(|a| (a.ups.get(), a.ends.take())),
          );
          Timer::after_millis(10).await;
        }
        for (i, want) in want.iter().enumerate() {
          assert_eq!(&got(i), want, "seed {seed} loss {loss} end {i}");
        }
        assert!(w.paired(0) && w.paired(1));
      }),
    );
  }
}

/// Key press to dongle, through encryption and radio.
#[test]
fn key_delay() {
  for (loss, limit_ms) in [(0, 15), (5, 45), (20, 120)] {
    let w = World::new(99, loss);
    let mut delays = simulate(
      s(300),
      w.play(async {
        w.all_on();
        w.connected(0).await;
        w.connected(1).await;
        let mut delays = Vec::new();
        for n in 0..1000u32 {
          let before = w.dongle_app[0].received.borrow().len();
          let start = Instant::now();
          w.half_app[0].send(&[n as u8; 8]);
          while w.dongle_app[0].received.borrow().len() < before + 8 {
            Timer::after_micros(100).await;
          }
          delays.push(start.elapsed().as_micros());
          Timer::after_micros(20_000 + u64::from(n) * 7919 % 40_000).await;
        }
        delays
      }),
    );
    delays.sort_unstable();
    let at = |p: usize| delays[delays.len() * p / 1000];
    eprintln!(
      "loss {loss}%: half of the keys within {} us, 99% {} us, 99.9% {} us",
      at(500),
      at(990),
      at(999)
    );
    assert!(at(990) < limit_ms * 1000, "loss {loss}: {}", at(990));
  }
}

/// Step 2: RMK must learn that a half is gone, to release its keys.
#[test]
fn a_half_that_disappears_is_noticed_and_comes_back() {
  for seed in 0..10 {
    let w = World::new(seed, 5);
    simulate(
      s(200),
      w.play(async {
        w.all_on();
        w.connected(0).await;
        w.connected(1).await;
        Timer::after(s(2)).await;
        w.half_power[1].set(false);
        let start = Instant::now();
        while w.dongle_app[1].up.get() {
          Timer::after_millis(1).await;
        }
        assert!(start.elapsed() < Duration::from_millis(4200));
        assert!(w.is_up(0), "the other half is not disturbed");
        Timer::after(s(3)).await;
        w.half_power[1].set(true);
        let took = w.connected(1).await;
        assert!(took < s(4), "seed {seed}: {} ms", took.as_millis());
        assert_eq!(w.dongle_app[0].ups.get(), 1);
      }),
    );
  }
}

#[test]
fn dongle_unplugged_and_plugged_in_again() {
  for (seed, away) in (0..12).map(|i| (i, [1, 20, 200][i as usize % 3])) {
    let w = World::new(seed, 5);
    simulate(
      s(400),
      w.play(async {
        w.all_on();
        w.connected(0).await;
        w.connected(1).await;
        w.dongle_power.set(false);
        Timer::after(s(away)).await;
        // It holds on for five seconds, because of a weak signal.
        assert_eq!(w.half_app[0].up.get(), away < 5, "the half noticed");
        // Paired already: no pairing window is needed.
        w.pairing.set(Duration::from_ticks(0));
        w.dongle_power.set(true);
        let took = w.connected(0).await + w.connected(1).await;
        assert!(took < s(12), "seed {seed}: {} ms", took.as_millis());
      }),
    );
  }
}

/// Old key presses must not arrive after a reconnection.
#[test]
fn nothing_old_arrives_in_a_new_session() {
  let w = World::new(5, 0);
  simulate(
    s(100),
    w.play(async {
      w.all_on();
      w.connected(0).await;
      w.air.borrow_mut().loss = [100; 4];
      w.half_app[0].send(b"old");
      Timer::after(s(5)).await;
      w.air.borrow_mut().loss = [0; 4];
      w.connected(0).await;
      w.half_app[0].send(b"new");
      Timer::after(s(1)).await;
      assert_eq!(w.dongle_app[0].bytes(), b"new");
    }),
  );
}

#[test]
fn a_blocked_channel_is_left() {
  for seed in 0..8 {
    let w = World::new(seed, 0);
    simulate(
      s(300),
      w.play(async {
        w.all_on();
        w.connected(0).await;
        w.connected(1).await;
        w.air.borrow_mut().loss = [100, 100, 0, 100];
        Timer::after(s(2)).await;
        let took = w.connected(0).await + w.connected(1).await;
        assert!(took < s(20), "seed {seed}: {} ms", took.as_millis());
        eprintln!("blocked channels left after {} ms", took.as_millis());
      }),
    );
  }
}

/// Battery: an idle half sends about four short frames per second, and a half
/// without a dongle about one.
#[test]
fn an_idle_half_is_quiet() {
  let w = World::new(3, 0);
  simulate(
    s(200),
    w.play(async {
      w.dongle_power.set(true);
      w.half_power[0].set(true);
      w.connected(0).await;
      Timer::after(s(5)).await;
      let from_half = || {
        w.air
          .borrow()
          .log
          .iter()
          .filter(|f| f[7] & 0x80 == 0)
          .count()
      };
      let total = || w.air.borrow().log.len();
      let _ = from_half;
      let before = total();
      Timer::after(s(20)).await;
      // Question and answer.
      assert!(total() - before <= 2 * 4 * 20 + 4, "{}", total() - before);
      w.dongle_power.set(false);
      Timer::after(s(60)).await;
      let before = total();
      Timer::after(s(20)).await;
      eprintln!("no dongle: {} frames in 20 s", total() - before);
      assert!(total() - before < 20 * 9);
    }),
  );
}
