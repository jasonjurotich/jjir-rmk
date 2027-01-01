//! Everything a half does: scan its keys and send them to the dongle.

use core::cell::RefCell;

use embassy_executor::{SendSpawner, Spawner};
use embassy_futures::join::{join4, join5};
use embassy_nrf::gpio::{Level, Output, OutputDrive};
use embassy_nrf::nvmc::Nvmc;
#[cfg(feature = "test-pair")]
use embassy_nrf::peripherals::USBD;
use embassy_nrf::peripherals::{NVMC, P0_13, RADIO, SAADC, WDT};
use embassy_nrf::radio::ieee802154::Radio;
use embassy_nrf::rng::Rng;
use embassy_nrf::{Peri, Peripherals};
use embassy_time::{Instant, Timer};
use keys::debounce::Debouncer;
use keys::{COLS, ROWS};
use rmk::core_traits::Runnable;
use rmk::matrix::Matrix;
use rmk::split::peripheral::run_rmk_split_peripheral;
use seclink::session::{self, Job};
use seclink::store::Store;
use seclink::wire::{HalfPort, Wire};
use static_cell::StaticCell;

use crate::board::{Irqs, KeyPins};
use crate::crypto::{self, Board, Random};
use crate::radio::BoardRadio;
use crate::{
  battery, key_pins, main_task, meter, player, remote, sleep, watch,
};

/// dBm, the same as ZMK. 4 costs twice the current, 8 three times.
const POWER: i8 = 0;

/// What the main task takes from the board.
struct Parts {
  id: usize,
  keys: Option<KeyPins>,
  radio: Peri<'static, RADIO>,
  flash: Peri<'static, NVMC>,
  adc: Peri<'static, SAADC>,
  watchdog: Peri<'static, WDT>,
  leds: Peri<'static, P0_13>,
  #[cfg(feature = "test-pair")]
  usb: Peri<'static, USBD>,
  seed: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
  Left,
  Right,
  /// The test half: a left one that plays by itself.
  Player,
}

pub fn start(kind: Kind, p: Peripherals, spawner: Spawner) {
  remote::check_last_end();
  meter::start();
  let mut random = Random::new(Rng::new_blocking(p.RNG));
  let keys = (kind != Kind::Player).then(|| {
    let mut pins = key_pins!(p);
    // The right half has the same six columns in the opposite order.
    if kind == Kind::Right {
      pins.cols.reverse();
    }
    pins
  });
  let parts = Parts {
    id: if kind == Kind::Right {
      crate::RIGHT
    } else {
      crate::LEFT
    },
    keys,
    radio: p.RADIO,
    flash: p.NVMC,
    adc: p.SAADC,
    watchdog: p.WDT,
    leds: p.P0_13,
    #[cfg(feature = "test-pair")]
    usb: p.USBD,
    seed: random.seed(),
  };
  let main = main_task::start();
  main.spawn(run(parts).expect("first task"));
  spawner.spawn(worker(random).expect("first task"));
}

#[embassy_executor::task]
async fn worker(random: Random) {
  crypto::worker(random).await
}

#[embassy_executor::task]
async fn scan(pins: KeyPins) {
  // A key that is down at the start is told only once, and only to those who
  // listen already: `run` goes first.
  Timer::after_millis(1).await;
  let debouncer = Debouncer::<ROWS, COLS>::default();
  Matrix::<_, _, _, ROWS, COLS, true>::new(pins.rows, pins.cols, debouncer)
    .run()
    .await
}

#[embassy_executor::task]
async fn run(parts: Parts) {
  static RADIO_WIRE: Wire = Wire::new();
  static APP_WIRE: Wire = Wire::new();
  static JOB: StaticCell<Job> = StaticCell::new();

  // Cuts the power of the LEDs and the display socket, which are not used.
  let _leds = Output::new(parts.leds, Level::Low, OutputDrive::Standard);
  let radio = BoardRadio::new(Radio::new(parts.radio, Irqs), POWER, parts.seed);
  let secrets =
    RefCell::new(Store::open(Nvmc::new(parts.flash), crate::SECRETS));
  // A half has one pair secret, in the first place.
  let mut board = Board {
    slot: 0,
    secrets: &secrets,
  };

  let play = parts.keys.is_none();
  if let Some(pins) = parts.keys {
    // Its own task: while a key is down it runs every millisecond, and nothing
    // else has to wake up with it.
    let main = SendSpawner::for_current_executor().await;
    main.spawn(scan(pins).expect("first task"));
  }
  let input = async {
    if play {
      player::run(&APP_WIRE).await
    }
  };
  // Only power-on lets a half without a partner look for one: waking happens
  // with any key, any time.
  let pairing_until = if remote::woken() {
    Instant::MIN
  } else {
    Instant::now() + crate::PAIRING
  };
  let session = session::run_half(
    parts.id as u8,
    &RADIO_WIRE,
    &APP_WIRE,
    &mut board,
    JOB.init_with(Job::new),
    pairing_until,
    &(),
  );
  let air = airlink::run_half(
    radio,
    crate::NET,
    parts.id as u8,
    &RADIO_WIRE,
    &APP_WIRE,
  );
  #[cfg(feature = "test-pair")]
  let mac = from_mac(parts.usb);
  #[cfg(not(feature = "test-pair"))]
  let mac = async {};
  join5(
    air,
    session,
    run_rmk_split_peripheral(HalfPort::new(&APP_WIRE)),
    join4(
      battery::run(parts.adc, &APP_WIRE),
      sleep::run(&APP_WIRE),
      watch::run(parts.watchdog),
      mac,
    ),
    input,
  )
  .await;
}

/// Lets the Mac give the test half new firmware.
#[cfg(feature = "test-pair")]
async fn from_mac(port: Peri<'static, USBD>) {
  use embassy_futures::join::join3;
  use keys::midi_port;
  use keys::status::Status;
  use midi::sysex::Request;

  use crate::{meter, remote, usb};

  static STATUS: Status = Status::new();
  let (mut device, output, input) = usb::test_half(port);
  let asked = |request| {
    match request {
      Request::Nap => sleep::off(),
      other => remote::asked(other),
    }
    None
  };
  join3(
    device.run(),
    midi_port::run(output, input, &STATUS, meter::health, asked),
    remote::watch_usb(),
  )
  .await;
}
