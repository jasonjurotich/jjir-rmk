//! Everything the dongle does: listen to both halves, be the keyboard, the
//! mouse and the MIDI port of the computer.

use core::cell::RefCell;

use airlink::Dongle;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::join::{join, join3, join4, join5};
use embassy_nrf::gpio::{Level, Output, OutputDrive};
use embassy_nrf::interrupt::{self, InterruptExt, Priority};
use embassy_nrf::nvmc::Nvmc;
use embassy_nrf::peripherals::{NVMC, P0_06, RADIO, USBD, WDT};
use embassy_nrf::radio::ieee802154::Radio;
use embassy_nrf::rng::Rng;
use embassy_nrf::{Peri, Peripherals};
use embassy_time::Instant;
use keys::midi_port;
use keys::status::{OfHalf, Status};
use keys::strength::Setting;
use keys::{behavior, grid, halves, keymap, pointer};
use midi::sysex::{Health, Request};
use rmk::config::PositionalConfig;
use rmk::core_traits::Runnable;
use rmk::keyboard::Keyboard;
use rmk::{KeymapData, initialize_keymap};
use seclink::session::{self, Job};
use seclink::store::Store;
use seclink::wire::Wire;
use static_cell::StaticCell;

use crate::board::Irqs;
use crate::crypto::{self, Board, Random};
use crate::radio::BoardRadio;
use crate::{main_task, meter, remote, usb, watch};

/// dBm, the most the chip can do: the dongle has no battery.
const POWER: i8 = 8;

static RADIO_TASKS: InterruptExecutor = InterruptExecutor::new();
#[embassy_nrf::pac::interrupt]
unsafe fn EGU0_SWI0() {
  // SAFETY: only from this handler, and `start` enabled it.
  unsafe { RADIO_TASKS.on_interrupt() }
}

/// Of the setting on the flash; the rest is the radio strength.
const GRID: u8 = grid::Saved::MASK;

static RADIO_WIRES: [Wire; 2] = [const { Wire::new() }; 2];
static APP_WIRES: [Wire; 2] = [const { Wire::new() }; 2];
static STATUS: Status = Status::new();
static STRENGTH: Setting = Setting::new();

struct Parts {
  usb: Peri<'static, USBD>,
  flash: Peri<'static, NVMC>,
  watchdog: Peri<'static, WDT>,
  /// The blue light of the XIAO; low is on.
  light: Peri<'static, P0_06>,
}

/// Three priorities: the radio answers a half within a millisecond whatever
/// happens; then keyboard, USB and sessions; the key exchanges come last.
pub fn start(p: Peripherals, spawner: Spawner) {
  remote::check_last_end();
  meter::start();
  let mut random = Random::new(Rng::new_blocking(p.RNG));
  let seed = random.seed();

  interrupt::EGU0_SWI0.set_priority(Priority::P3);
  let radio = RADIO_TASKS.start(interrupt::EGU0_SWI0);
  radio.spawn(air(p.RADIO, seed).expect("first task"));

  let main = main_task::start();
  let parts = Parts {
    usb: p.USBD,
    flash: p.NVMC,
    watchdog: p.WDT,
    light: p.P0_06,
  };
  main.spawn(run(parts).expect("first task"));

  spawner.spawn(worker(random).expect("first task"));
}

#[embassy_executor::task]
async fn air(radio: Peri<'static, RADIO>, seed: u32) {
  let radio = BoardRadio::new(Radio::new(radio, Irqs), POWER, seed);
  Dongle {
    net: crate::NET,
    wires: [&RADIO_WIRES[0], &RADIO_WIRES[1]],
    listener: &STATUS,
  }
  .run(radio)
  .await
}

#[embassy_executor::task]
async fn worker(random: Random) {
  crypto::worker(random).await
}

#[embassy_executor::task]
async fn run(parts: Parts) {
  static JOBS: [StaticCell<Job>; 2] = [const { StaticCell::new() }; 2];
  static KEYMAP: StaticCell<KeymapData<4, 12, { keys::LAYERS }>> =
    StaticCell::new();

  let secrets =
    RefCell::new(Store::open(Nvmc::new(parts.flash), crate::SECRETS));
  let until = Instant::now() + crate::PAIRING;
  let half = async |i: usize| {
    let mut board = Board {
      slot: i,
      secrets: &secrets,
    };
    let status = OfHalf(&STATUS, i);
    let session = session::run_dongle(
      i as u8,
      &RADIO_WIRES[i],
      &APP_WIRES[i],
      &mut board,
      JOBS[i].init_with(Job::new),
      until,
      &status,
    );
    join(session, halves::run(i, &APP_WIRES[i], &STATUS)).await;
  };

  let layers = KEYMAP.init_with(|| {
    let mut layers = keymap::KEYMAP;
    if cfg!(feature = "test-pair") {
      layers[0] = layers[usize::from(keymap::NOTES)];
    }
    KeymapData::new(layers)
  });
  let mut behavior = behavior::config();
  let place = PositionalConfig::default();
  let keymap = initialize_keymap(layers, &mut behavior, &place).await;
  let mut keyboard = Keyboard::new(&keymap);
  let (mut usb, output, input, exact) = usb::keyboard(parts.usb);

  let mut light = Output::new(parts.light, Level::High, OutputDrive::Standard);

  let health = || Health {
    strength: STRENGTH.now(),
    ..meter::health()
  };
  let asked = |request| {
    match request {
      Request::Strength(n) if cfg!(feature = "test-pair") => STRENGTH.set(n),
      Request::Picture if cfg!(feature = "test-pair") => {
        let at = |x, y| pointer::Place { x, y };
        let part = pointer::FULL / 4;
        pointer::go(pointer::Act::Shot(at(part, part), at(2 * part, 3 * part)));
      }
      request => remote::asked(request),
    }
    None
  };
  let saved = secrets.borrow().setting();
  // Failed: the old choice comes back after a restart.
  let save = |mask: u8, bits: u8| {
    let mut secrets = secrets.borrow_mut();
    let all = secrets.setting() & !mask | bits;
    secrets.set_setting(all);
  };
  let wires = [&APP_WIRES[0], &APP_WIRES[1]];
  let strength = STRENGTH.run(wires, saved & !GRID, |n| save(!GRID, n & !GRID));
  let grid = grid::run(
    &keymap,
    grid::Saved::from_bits(saved),
    |on| light.set_level((!on).into()),
    |saved| save(GRID, saved.bits()),
  );

  join5(
    join4(keyboard.run(), grid, pointer::run(exact), strength),
    usb.run(),
    midi_port::run(output, input, &STATUS, health, asked),
    join(half(0), half(1)),
    join3(
      STATUS.follow_batteries(),
      watch::run(parts.watchdog),
      remote::watch_usb(),
    ),
  )
  .await;
}
