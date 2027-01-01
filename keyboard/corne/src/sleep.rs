//! Turns a half off when nobody types, as ZMK does (its "deep sleep").
//!
//! The chip keeps only its pins: every column is high, so any key lifts its
//! row, and that starts the firmware from the beginning.

use embassy_futures::select::{Either3, select3};
use embassy_nrf::pac;
use embassy_nrf::pac::gpio::vals::{Detectmode, Dir, Input, Pull, Sense};
use embassy_time::{Duration, Instant, Timer};
use keys::early::Early;
use keys::{COLS, ROWS};
use rmk::event::{
  EventSubscriber, KeyboardEvent, KeyboardEventSource, SubscribableEvent,
  publish_event,
};
use seclink::wire::Wire;

use crate::board::{COL_PINS, ROW_PINS};
use crate::remote;

/// The same as `CONFIG_ZMK_IDLE_SLEEP_TIMEOUT`.
const AFTER: Duration = Duration::from_secs(15 * 60);

/// Keys typed before the first connection are sent if it comes this soon after
/// waking. Later nobody expects them any more.
const FRESH: Duration = Duration::from_secs(3);

/// The bootloader waits 500 ms for a second click on reset at every start,
/// also after a sleep, and the key that woke the half is up again by then.
/// With this value (its `DFU_MAGIC_SKIP`) it does not wait, once.
const NO_WAIT: u32 = 0x6D;

/// Part of the main task. It also repeats keys that are still down when a new
/// connection starts, because the dongle does not know them: the one that woke
/// the half, or Shift.
pub async fn run(app: &Wire) -> ! {
  let mut keys = KeyboardEvent::subscriber();
  // For each key that is down, the connection that heard of it, or 0.
  let mut down = [[None; COLS]; ROWS];
  // Only after waking: keys typed at any other time without a connection are
  // gone.
  let mut early = remote::woken().then(Early::default);
  let mut last = None;
  let mut end = Instant::now() + AFTER;
  loop {
    let next =
      select3(keys.next_event(), app.next_connection(last), Timer::at(end));
    match next.await {
      Either3::First(event) => {
        end = Instant::now() + AFTER;
        if let KeyboardEventSource::Key(at) = event.source {
          down[at.row as usize][at.col as usize] =
            event.pressed.then(|| app.number());
          if let Some(early) = &mut early
            && !app.is_up()
          {
            early.add((at.row, at.col, event.pressed));
          }
        }
      }
      Either3::Second(connection) => {
        last = Some(connection.number());
        // All at once, so that no new key comes in between.
        if let Some(early) = early.take()
          && Instant::now() < Instant::MIN + FRESH
        {
          for &(row, col, pressed) in early.all() {
            publish_event(KeyboardEvent::key(row, col, pressed));
            if early.is_down(row, col) {
              down[row as usize][col as usize] = last;
            }
          }
        }
        for (row, keys) in down.iter_mut().enumerate() {
          for (col, key) in keys.iter_mut().enumerate() {
            if key.is_some() && *key != last {
              *key = last;
              publish_event(KeyboardEvent::key(row as u8, col as u8, true));
            }
          }
        }
      }
      Either3::Third(()) => off(),
    }
  }
}

/// A test half has no keys that could wake it, so there the rows are lifted
/// and it starts again at once.
const PULL: Pull = if cfg!(feature = "test-pair") {
  Pull::Pullup
} else {
  Pull::Pulldown
};

pub fn off() -> ! {
  let port = |n| if n == 0 { pac::P0 } else { pac::P1 };
  // Nothing may touch the pins any more.
  cortex_m::interrupt::disable();
  for (n, pin) in COL_PINS {
    port(n).outset().write(|w| w.0 = 1 << pin);
    port(n).dirset().write(|w| w.0 = 1 << pin);
  }
  for (n, pin) in ROW_PINS {
    port(n).pin_cnf(pin).write(|w| {
      w.set_dir(Dir::Input);
      w.set_input(Input::Connect);
      w.set_pull(PULL);
    });
  }
  // 10 us, until the rows follow.
  cortex_m::asm::delay(640);
  for n in [0, 1] {
    port(n)
      .detectmode()
      .write(|w| w.set_detectmode(Detectmode::Default));
    port(n).latch().write(|w| w.0 = u32::MAX);
  }
  for (n, pin) in ROW_PINS {
    // A key that lies pressed, in a bag, must not start it again and again:
    // then the release does.
    let held = port(n).in_().read().0 >> pin & 1 == 1;
    let sense = if held && PULL == Pull::Pulldown {
      Sense::Low
    } else {
      Sense::High
    };
    port(n).pin_cnf(pin).modify(|w| w.set_sense(sense));
  }
  // The next start must see only its own reason.
  let why = pac::POWER.resetreas().read();
  pac::POWER.resetreas().write_value(why);
  pac::POWER
    .gpregret()
    .write_value(pac::power::regs::Gpregret(NO_WAIT));
  embassy_nrf::power::set_system_off();
  loop {
    cortex_m::asm::dsb();
    cortex_m::asm::wfe();
  }
}
