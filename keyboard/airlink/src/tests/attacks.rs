//! What must never happen: a stranger, a forged key press, a readable one.

use std::vec::Vec;

use embassy_time::{Duration, Instant, Timer};
use seclink::session::{Bonds, End};

use super::s;
use crate::sim::world::{World, simulate};

async fn never_up(w: &World, i: usize, time: Duration) {
  let start = Instant::now();
  while start.elapsed() < time {
    assert!(!w.half_app[i].up.get() && !w.dongle_app[i].up.get());
    Timer::after_millis(1).await;
  }
}

#[test]
fn no_new_half_after_the_pairing_time() {
  let w = World::new(1, 0);
  simulate(
    s(200),
    w.play(async {
      w.pairing.set(s(10));
      w.dongle_power.set(true);
      Timer::after(s(11)).await;
      w.half_power[0].set(true);
      never_up(&w, 0, s(60)).await;
      assert!(w.dongle_app[0].ends.borrow().contains(&End::Stranger));
    }),
  );
}

#[test]
fn strangers_are_refused_even_while_pairing() {
  // 0: half has another secret. 1: half has none, dongle has one.
  // 2: dongle has none, half has one. 3: the dongle's offer is another.
  for case in 0..4 {
    let w = World::new(case, 0);
    let sure = |b| Bonds {
      sure: Some([b; 32]),
      offered: None,
    };
    let offered = Bonds {
      sure: None,
      offered: Some([2; 32]),
    };
    let (half, dongle) = match case {
      0 => (sure(1), sure(2)),
      1 => (Bonds::default(), sure(2)),
      2 => (sure(1), Bonds::default()),
      _ => (sure(1), offered),
    };
    w.half_flash[0].bonds.set(half);
    w.dongle_flash[0].bonds.set(dongle);
    simulate(
      s(200),
      w.play(async {
        w.all_on();
        never_up(&w, 0, s(60)).await;
        assert!(w.is_up(1), "the real other half still works");
      }),
    );
    assert_eq!(w.half_flash[0].bonds.get(), half, "secret kept");
    assert_eq!(w.dongle_flash[0].bonds.get(), dongle, "secret kept");
  }
}

/// Power lost right after each flash write, on either side.
#[test]
fn pairing_survives_a_power_cut_at_every_step() {
  for seed in 0..6 {
    for (dongle_side, saves) in [(true, 0), (true, 1), (false, 0)] {
      let w = World::new(seed, 10);
      let (flash, power) = if dongle_side {
        (&w.dongle_flash[0], &w.dongle_power)
      } else {
        (&w.half_flash[0], &w.half_power[0])
      };
      flash.cut_after.set(Some(saves));
      simulate(
        s(200),
        w.play(async {
          w.all_on();
          while power.get() {
            Timer::after_millis(1).await;
          }
          Timer::after(s(3)).await;
          power.set(true);
          w.connected(0).await;
          assert!(w.paired(0), "seed {seed} {dongle_side} {saves}");
        }),
      );
    }
  }
}

/// A flash that does not store the secret must not look paired.
#[test]
fn a_broken_flash_never_connects() {
  for dongle_side in [true, false] {
    let w = World::new(4, 0);
    let broken = if dongle_side {
      &w.dongle_flash[0]
    } else {
      &w.half_flash[0]
    };
    broken.broken.set(true);
    simulate(
      s(100),
      w.play(async {
        w.all_on();
        Timer::after(s(1)).await;
        let start = Instant::now();
        while start.elapsed() < s(40) {
          assert!(!w.dongle_app[0].up.get());
          Timer::after_millis(1).await;
        }
      }),
    );
  }
}

/// An attacker changes frames and repeats old ones all the time. The link may
/// break, but what arrives is always what was typed, in order.
#[test]
fn forged_and_repeated_frames_never_become_keys() {
  let mut arrived = 0;
  for seed in 0..20 {
    let w = World::new(seed, 5);
    simulate(
      s(300),
      w.play(async {
        w.all_on();
        w.connected(0).await;
        {
          let mut air = w.air.borrow_mut();
          air.forge = 3;
          air.replay = 20;
        }
        for n in 0..=255u8 {
          w.half_app[0].send(&[n]);
          Timer::after_millis(60).await;
        }
        Timer::after(s(2)).await;
      }),
    );
    let got = w.dongle_app[0].bytes();
    assert!(got.windows(2).all(|p| p[0] < p[1]), "seed {seed}: {got:?}");
    arrived += got.len();
  }
  std::eprintln!("under attack {arrived} of {} keys arrived", 20 * 256);
  assert!(arrived > 0);
}

#[test]
fn nothing_readable_on_the_air() {
  let w = World::new(8, 0);
  let text = b"my very secret password";
  simulate(
    s(60),
    w.play(async {
      w.all_on();
      w.connected(0).await;
      for _ in 0..20 {
        w.half_app[0].send(text);
        w.dongle_app[0].send(text);
        Timer::after_millis(50).await;
      }
      Timer::after(s(1)).await;
    }),
  );
  assert_eq!(w.dongle_app[0].bytes().len(), 20 * text.len());
  let secret = w.half_flash[0].bonds.get().sure.expect("paired");
  let air = w.air.borrow();
  let all: Vec<u8> = air.log.iter().flatten().copied().collect();
  let seen = |piece: &[u8]| {
    let whole = air
      .log
      .iter()
      .any(|f| f.windows(piece.len()).any(|x| x == piece));
    whole || all.windows(piece.len()).any(|x| x == piece)
  };
  assert!(!seen(&text[..6]) && !seen(&secret[..6]));
  // The same search does find something that is sent in clear.
  assert!(
    seen(&seclink::crypto::bond_id(Some(&secret))) || {
      // Only sent from the second session on.
      w.half_app[0].ups.get() == 1
    }
  );
}

/// A half without a secret does not accept a dongle that appears later.
#[test]
fn no_new_dongle_after_the_pairing_time() {
  let w = World::new(1, 0);
  simulate(
    s(200),
    w.play(async {
      w.pairing.set(s(10));
      w.half_power[0].set(true);
      Timer::after(s(11)).await;
      w.dongle_power.set(true);
      never_up(&w, 0, s(60)).await;
      w.half_power[0].set(false);
      Timer::after(s(3)).await;
      w.dongle_power.set(false);
      Timer::after(s(1)).await;
      w.all_on();
      w.connected(0).await;
    }),
  );
}

/// "Cannot read the secret" is not "there is none".
#[test]
fn an_unreadable_flash_does_not_pair_again() {
  for dongle_side in [true, false] {
    let w = World::new(6, 0);
    let flash = if dongle_side {
      &w.dongle_flash[0]
    } else {
      &w.half_flash[0]
    };
    flash.unreadable.set(true);
    simulate(
      s(100),
      w.play(async {
        w.all_on();
        never_up(&w, 0, s(40)).await;
      }),
    );
  }
}

/// An attacker silences a half and answers in its place with copies of its
/// (public) frame headers: the dongle must still release its keys.
#[test]
fn a_forged_sign_of_life_does_not_keep_keys_pressed() {
  for seed in 0..5 {
    let w = World::new(seed, 0);
    simulate(
      s(100),
      w.play(async {
        w.all_on();
        w.connected(0).await;
        Timer::after(s(1)).await;
        let last = w.last_frame_of_half(0);
        w.half_power[0].set(false);
        let start = Instant::now();
        while w.dongle_app[0].up.get() {
          assert!(start.elapsed() < Duration::from_millis(4200));
          w.inject(&last[..radiolink::HEADER_LEN]).await;
          Timer::after_millis(50).await;
        }
      }),
    );
  }
}

/// `Open` frames of a stranger must neither end a session nor keep the real
/// half from coming back.
#[test]
fn forged_opens_do_not_disturb() {
  for seed in 0..5 {
    let w = World::new(seed, 0);
    simulate(
      s(200),
      w.play(async {
        w.all_on();
        w.connected(0).await;
        let mut open =
          w.last_frame_of_half(0)[..radiolink::HEADER_LEN].to_vec();
        open[7] = 1;
        for n in 0..200u8 {
          open[8] = n;
          w.inject(&open).await;
          Timer::after_millis(30).await;
        }
        assert_eq!(w.dongle_app[0].ups.get(), 1, "session kept");
        // The half is away and somebody pretends to be it for a minute.
        w.half_power[0].set(false);
        for n in 0..300u32 {
          open[8..12].copy_from_slice(&n.to_le_bytes());
          w.inject(&open).await;
          Timer::after_millis(200).await;
        }
        w.half_power[0].set(true);
        let took = w.connected(0).await;
        assert!(took < s(8), "seed {seed}: {} ms", took.as_millis());
      }),
    );
  }
}

/// The attacker acknowledges a key release in the dongle's name, so the half
/// never sends it again, and renumbers what follows. The dongle must notice.
#[test]
fn a_removed_frame_ends_the_session() {
  use seclink::crypto::{Error, Opener, Sealer};
  let key = [7; 32];
  let (mut sealer, mut opener) = (Sealer::new(&key), Opener::new(&key));
  let mut frames = [[0u8; 24]; 3];
  for (n, frame) in frames.iter_mut().enumerate() {
    sealer.seal(6, &[n as u8; 4], frame).unwrap();
  }
  assert_eq!(opener.open(6, &mut frames[0].clone()), Ok(&[0u8; 4][..]));
  assert_eq!(opener.open(6, &mut frames[2].clone()), Err(Error::Missing));
  assert_eq!(opener.open(6, &mut frames[0].clone()), Err(Error::Replay));
  assert_eq!(opener.open(5, &mut frames[1].clone()), Err(Error::Forged));
  assert_eq!(opener.open(6, &mut frames[1].clone()), Ok(&[1u8; 4][..]));
}

/// A stranger opens a session in the name of a half that is off and keeps it
/// alive. The real half must still get in while that goes on.
#[test]
fn a_stranger_cannot_occupy_the_place_of_a_half() {
  for seed in 0..10 {
    let w = World::new(seed, 0);
    simulate(
      s(200),
      w.play(async {
        w.all_on();
        w.connected(0).await;
        let mut open =
          w.last_frame_of_half(0)[..radiolink::HEADER_LEN].to_vec();
        open[7] = 1;
        open[8] ^= 0x55;
        w.half_power[0].set(false);
        Timer::after(s(3)).await;
        let attack = async {
          loop {
            w.inject(&open).await;
            Timer::after_millis(50).await;
          }
        };
        let half = async {
          Timer::after(s(5)).await;
          w.half_power[0].set(true);
          w.connected(0).await
        };
        match embassy_futures::select::select(half, attack).await {
          embassy_futures::select::Either::First(took) => {
            assert!(took < s(20), "seed {seed}: {} ms", took.as_millis());
          }
          embassy_futures::select::Either::Second(()) => unreachable!(),
        }
      }),
    );
  }
}
