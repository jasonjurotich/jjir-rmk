//! What the firmwares of the two halves and of the dongle share.
#![no_std]

pub mod battery;
pub mod board;
pub mod crypto;
pub mod dongle;
pub mod half;
mod listening;
mod main_task;
pub mod meter;
pub mod player;
pub mod radio;
pub mod remote;
pub mod sleep;
pub mod stack;
pub mod usb;
pub mod watch;

use embassy_nrf::config::{Config, Debug, HfclkSource, LfclkSource};
use embassy_nrf::pac::CLOCK;
use embassy_nrf::pac::clock::vals::Lfclksrc;
use embassy_nrf::{Peripherals, pac};
use embassy_time::Duration;

/// Which keyboard this is on the air. The test pair is another one.
pub const NET: u32 = if cfg!(feature = "test-pair") {
  0x434F_5254
} else {
  0x434F_5231
};
pub const NAME: &str = if cfg!(feature = "test-pair") {
  "Corne TEST"
} else {
  "Corne"
};
pub const MIDI_NAME: &str = if cfg!(feature = "test-pair") {
  "Corne TEST MIDI"
} else {
  "Corne MIDI"
};

pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;

/// Two flash pages for the pair secrets; build.rs keeps them free.
pub const SECRETS: u32 = 0xEA000;
/// How long after power-on new partners are accepted.
pub const PAIRING: Duration = Duration::from_secs(5 * 60);

/// Both boards carry a 32.768 kHz crystal; the radio needs the 32 MHz one.
/// Converter settings as in the ZMK build: the second one on, the first off.
pub fn clocks() -> Config {
  let mut config = Config::default();
  config.hfclk_source = HfclkSource::ExternalXtal;
  config.lfclk_source = LfclkSource::ExternalXtal;
  // Embassy would write the permanent settings of the chip to allow debugging.
  config.debug = Debug::NotConfigured;
  config.dcdc.reg0 = false;
  config.dcdc.reg0_voltage = None;
  config.dcdc.reg1 = true;
  config
}

/// The start of a half. Embassy waits 0.25 s for the slow crystal, too long for
/// the key that woke the half: it is up again by then. So after a sleep time
/// begins with the built-in clock, and the crystal takes over by itself when
/// it is ready.
pub fn start_half() -> Peripherals {
  let mut config = clocks();
  let woken = pac::POWER.resetreas().read().off();
  if woken {
    config.lfclk_source = LfclkSource::InternalRC;
  }
  let board = embassy_nrf::init(config);
  if woken {
    // The source may change only while the clock stands still. Nothing uses it
    // yet: a sleep also ends the watchdog, which would keep it running.
    CLOCK.tasks_lfclkstop().write_value(1);
    while CLOCK.lfclkstat().read().state() {}
    CLOCK.lfclksrc().write(|w| w.set_src(Lfclksrc::Xtal));
    CLOCK.tasks_lfclkstart().write_value(1);
  }
  board
}

/// Nothing can show a message here, so a crash restarts the board.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
  remote::crashed()
}

/// Also what happens when the stack is too small, see build.rs.
#[cortex_m_rt::exception]
unsafe fn HardFault(_: &cortex_m_rt::ExceptionFrame) -> ! {
  remote::crashed()
}
