//! The computer can give the two TEST boards new firmware without anybody
//! touching them. A test board waits in the bootloader, where its drive appears,
//! when the computer asks for it (`testpair flash`), and when
//! - it crashed, hung or used too much stack;
//! - it has USB power but no computer talked to it for a minute.
//!
//! The boards of a real keyboard never do that: they need a double tap on reset.
//! Without a computer the bootloader starts the firmware again after 3 s.

use core::sync::atomic::{AtomicBool, Ordering};

use embassy_nrf::pac;
use embassy_time::Timer;
use midi::sysex::Request;

const TEST: bool = cfg!(feature = "test-pair");
const PATIENCE_S: u32 = 60;

fn bootloader() -> ! {
  rmk::boot::jump_to_bootloader();
  cortex_m::peripheral::SCB::sys_reset()
}

/// After a crash.
pub fn crashed() -> ! {
  if TEST {
    bootloader()
  }
  cortex_m::peripheral::SCB::sys_reset()
}

static WOKEN: AtomicBool = AtomicBool::new(false);

/// Call it at the start: was the last end a hang?
pub fn check_last_end() {
  let why = pac::POWER.resetreas().read();
  // It stays until somebody clears it (by writing it back), and would count
  // again next time.
  pac::POWER.resetreas().write_value(why);
  WOKEN.store(why.off(), Ordering::Relaxed);
  if TEST && (why.dog() || why.lockup()) {
    bootloader()
  }
}

/// Did this start end a sleep, not a time without power?
pub fn woken() -> bool {
  WOKEN.load(Ordering::Relaxed)
}

/// The computer asked for it.
pub fn asked(request: Request) {
  if TEST && request == Request::Flash {
    bootloader()
  }
  if TEST && request == Request::Freeze {
    loop {
      core::hint::spin_loop();
    }
  }
}

/// Part of the main task.
pub async fn watch_usb() {
  let mut alone = 0;
  while TEST {
    Timer::after_secs(1).await;
    let power = pac::POWER.usbregstatus().read().vbusdetect();
    // The computer gives every device a number.
    let known = pac::USBD.usbaddr().read().addr() != 0;
    alone = if power && !known { alone + 1 } else { 0 };
    if alone > PATIENCE_S {
      bootloader()
    }
  }
}
