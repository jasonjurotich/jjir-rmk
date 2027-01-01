//! The whole way of a key: the half's message, encryption, lossy air, the
//! dongle's radio and session, RMK's keyboard, the USB report and MIDI.

use std::boxed::Box;
use std::cell::RefCell;
use std::vec::Vec;
use std::{println, vec};

use airlink::sim::world::{World, simulate};
use embassy_futures::select::select4;
use embassy_time::{Duration, Instant, Timer};
use midi::outbox::TRANSFER;
use rmk::channel::USB_REPORT_CHANNEL;
use rmk::config::PositionalConfig;
use rmk::core_traits::Runnable;
use rmk::hid::Report;
use rmk::keyboard::Keyboard;
use rmk::keymap::{KeyMap, KeymapData};

use super::halves::message;
use super::play::ms;
use crate::midi_port::{self, Input, Output};
use crate::status::Status;

struct Mac {
  keys: RefCell<Vec<(Instant, [u8; 6])>>,
  midi: RefCell<Vec<[u8; 4]>>,
  requests: RefCell<Vec<Vec<u8>>>,
}

impl Output for &Mac {
  async fn write(&mut self, data: &[u8]) -> bool {
    ms(1).await;
    self.midi.borrow_mut().extend(data.as_chunks::<4>().0);
    true
  }
}

impl Input for &Mac {
  async fn read(&mut self, buf: &mut [u8; TRANSFER]) -> Option<usize> {
    loop {
      if let Some(request) = self.requests.borrow_mut().pop() {
        buf[..request.len()].copy_from_slice(&request);
        return Some(request.len());
      }
      ms(1).await;
    }
  }
}

impl Mac {
  fn now(&self) -> Vec<u8> {
    let keys = self.keys.borrow();
    let mut now = keys.last().map_or(vec![], |(_, k)| k.to_vec());
    now.retain(|k| *k != 0);
    now.sort();
    now
  }
}

/// Runs the simulated boards with the real dongle code behind the radio.
fn system<T>(
  seed: u64,
  loss: u32,
  limit: u64,
  scenario: impl AsyncFnOnce(&World, &Mac) -> T,
) -> T {
  static STATUS: Status = Status::new();
  let mut world = World::new(seed, loss);
  world.dongle_runs = Some(|half, wire| {
    Box::pin(async move { crate::halves::run(half, wire, &STATUS).await })
  });
  let mac = Mac {
    keys: RefCell::default(),
    midi: RefCell::default(),
    requests: RefCell::default(),
  };
  simulate(Duration::from_secs(limit), async {
    rmk::state::set_usb_state(rmk::types::connection::UsbState::Configured);
    let data = Box::leak(Box::new(KeymapData::new(crate::keymap::KEYMAP)));
    let behavior = Box::leak(Box::new(crate::behavior::config()));
    let place = Box::leak(Box::new(PositionalConfig::default()));
    let keymap = Box::leak(Box::new(KeyMap::new(data, behavior, place).await));
    let mut keyboard = Keyboard::new(keymap);
    let reports = async {
      loop {
        if let Report::KeyboardReport(r) = USB_REPORT_CHANNEL.receive().await {
          mac.keys.borrow_mut().push((Instant::now(), r.keycodes));
        }
      }
    };
    let midi = midi_port::run(&mac, &mac, &STATUS, Default::default, |_| None);
    let mut out = None;
    let play = async {
      out = Some(world.play(scenario(&world, &mac)).await);
    };
    select4(play, keyboard.run(), reports, midi).await;
    out.unwrap()
  })
}

/// Keys without a second meaning: half, row, column, HID number.
const PLAIN: [(usize, u8, u8, u8); 10] = [
  (0, 0, 1, 0x14),
  (0, 0, 4, 0x15),
  (0, 0, 5, 0x17),
  (0, 1, 5, 0x0A),
  (0, 2, 5, 0x05),
  (1, 0, 0, 0x1C),
  (1, 0, 1, 0x18),
  (1, 0, 4, 0x13),
  (1, 1, 0, 0x0B),
  (1, 2, 0, 0x11),
];

/// Two hands type at random. Every press and release arrives once.
#[test]
fn typing_over_bad_air() {
  let mut delays = vec![];
  for seed in 0..4 {
    let loss = [0, 5, 10, 20][seed as usize];
    system(seed, loss, 200, async |w, mac| {
      w.all_on();
      w.connected(0).await;
      w.connected(1).await;
      ms(100).await;
      let mut down = [false; PLAIN.len()];
      let mut x = seed as u32 + 99;
      for _ in 0..300 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        let i = x as usize % PLAIN.len();
        let (half, row, col, _) = PLAIN[i];
        if !down[i] && down.iter().filter(|d| **d).count() >= 5 {
          continue;
        }
        down[i] = !down[i];
        w.half_app[half].send(&message(row, col, down[i]));
        let start = Instant::now();
        let mut want: Vec<u8> = PLAIN
          .iter()
          .zip(down)
          .filter_map(|(k, down)| down.then_some(k.3))
          .collect();
        want.sort();
        while mac.now() != want {
          assert!(start.elapsed() < Duration::from_millis(900));
          Timer::after_micros(100).await;
        }
        delays.push(start.elapsed().as_micros());
        ms(u64::from(x >> 8) % 60).await;
      }
    });
  }
  delays.sort();
  let at = |p: usize| delays[delays.len() * p / 1000];
  println!(
    "press to USB report: half {} us, 99% {} us",
    at(500),
    at(990)
  );
}

/// The battery of a half dies while its keys are down.
#[test]
fn a_dead_half_leaves_no_key_pressed() {
  for seed in 0..5 {
    system(seed, 10, 200, async |w, mac| {
      w.all_on();
      w.connected(0).await;
      w.connected(1).await;
      ms(100).await;
      w.half_app[0].send(&message(0, 1, true));
      w.half_app[1].send(&message(0, 0, true));
      ms(200).await;
      assert_eq!(mac.now(), [0x14, 0x1C]);
      w.half_power[0].set(false);
      let start = Instant::now();
      while mac.now() != [0x1C] {
        assert!(start.elapsed() < Duration::from_millis(4300));
        ms(1).await;
      }
      w.half_power[0].set(true);
      w.connected(0).await;
      ms(200).await;
      assert_eq!(mac.now(), [0x1C], "the other half was not disturbed");
      w.half_app[0].send(&message(0, 4, true));
      ms(200).await;
      assert_eq!(mac.now(), [0x15, 0x1C]);
    });
  }
}

/// Notes and chords over the air, and the question about the battery.
#[test]
fn midi_over_the_air() {
  system(3, 5, 100, async |w, mac| {
    w.all_on();
    w.connected(0).await;
    w.connected(1).await;
    ms(100).await;
    let key = async |row, col, down| {
      w.half_app[0].send(&message(row, col, down));
      ms(60).await;
    };
    // Hold D, tap Q: the notes layer.
    key(1, 3, true).await;
    ms(200).await;
    key(0, 1, true).await;
    key(0, 1, false).await;
    key(1, 3, false).await;
    key(1, 1, true).await;
    key(1, 1, false).await;
    assert_eq!(*mac.midi.borrow(), [[9, 0x90, 60, 127], [8, 0x80, 60, 127]]);
    mac.midi.borrow_mut().clear();
    mac
      .requests
      .borrow_mut()
      .push(vec![4, 0xF0, 0x7D, 0x5A, 6, 1, 0xF7, 0]);
    ms(20).await;
    assert_eq!(
      *mac.midi.borrow(),
      [
        [4, 0xF0, 0x7D, 0x5A],
        [4, 2, 2, 1],
        [4, 0, 0x7F, 2],
        [7, 0, 0x7F, 0xF7],
      ]
    );
  });
}
