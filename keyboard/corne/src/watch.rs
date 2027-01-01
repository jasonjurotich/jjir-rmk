//! Restarts the board if its radio loop or its main task stands still.

use core::sync::atomic::{AtomicU32, Ordering};

use embassy_nrf::Peri;
use embassy_nrf::peripherals::WDT;
use embassy_nrf::wdt::{Config, Watchdog, WatchdogHandle};
use embassy_time::{Duration, Instant, Timer};

static RADIO: AtomicU32 = AtomicU32::new(0);

/// The radio did something.
pub fn radio_alive() {
  RADIO.fetch_add(1, Ordering::Relaxed);
}

/// A board that stands still restarts this long after its last sign of life.
const TIMEOUT_S: u32 = 6;
const CHECK: Duration = Duration::from_secs(2);
/// Longer than the longest pause of a half that finds no dongle (8 s).
const RADIO_PAUSE: Duration = Duration::from_secs(12);

/// Part of the main task, so it also stops when that one hangs.
pub async fn run(wdt: Peri<'static, WDT>) -> ! {
  let mut config = Config::default();
  config.timeout_ticks = TIMEOUT_S * 32_768;
  // It runs on through a restart by software, and nothing changes its time
  // then: after an update without a power cut it may be that of the old
  // firmware. Feeding it is the same.
  let mut dog = match Watchdog::try_new(wdt, config) {
    Ok((_, [dog])) => dog,
    // SAFETY: nobody else has this handle.
    Err(_) => unsafe { WatchdogHandle::steal::<WDT>(0) },
  };
  // An old one may be short of time already.
  dog.feed();
  let mut last = RADIO.load(Ordering::Relaxed);
  let mut heard = Instant::now();
  loop {
    Timer::after(CHECK).await;
    let now = RADIO.load(Ordering::Relaxed);
    if now != last {
      heard = Instant::now();
    }
    last = now;
    if heard.elapsed() < RADIO_PAUSE {
      dog.feed();
    }
  }
}
