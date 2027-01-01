//! The peripherals of the nRF52840 that the firmware uses.
//!
//! They all follow one pattern: peripheral n is at 0x4000_0000 + n * 0x1000
//! and has interrupt n; its event k is at 0x100 + 4 * k and enabled by bit k
//! of INTENSET. Tasks are the registers below 0x100.

mod bus;
mod gpio;
mod radio;
mod simple;
pub mod usb;

use std::collections::HashMap;

pub use bus::OnBus;
pub use gpio::Pin;
use radio::Radio;
pub use radio::{Fate, Frame};
use usb::Usb;

/// Cycles of the 64 MHz processor.
pub const SECOND: u64 = 64_000_000;
pub const MS: u64 = SECOND / 1000;
pub const US: u64 = MS / 1000;

/// The part of the flash that the firmware may write: the pair secrets.
pub const SECRETS: u32 = 0xEA000;
pub const SECRETS_END: u32 = 0xEC000;
const FLASH_END: u32 = 0x10_0000;

const CLOCK: usize = 0x00;
const RADIO: usize = 0x01;
const GPIOTE: usize = 0x06;
const SAADC: usize = 0x07;
const RNG: usize = 0x0D;
const WDT: usize = 0x10;
const RTC1: usize = 0x11;
const NVMC: usize = 0x1E;
const USBD: usize = 0x27;

/// Something that will happen later.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Due {
  Event(usize, u32),
  /// The radio's next step; void if the radio did something else since.
  Radio(u32),
  FrameStart(u64),
  FrameEnd(u64),
  Sampled,
  Watchdog(u32),
}

/// Memory traffic of a peripheral, done by the board after the instruction.
#[derive(Debug)]
pub enum Dma {
  Send { at: u32, len: usize },
  Write { at: u32, data: Vec<u8> },
  UsbIn { ep: usize, at: u32, len: usize },
}

/// A register that keeps its value through a restart and a sleep.
const KEPT: u32 = 0x4000_051C;

/// What costs the battery, in cycles.
#[derive(Clone, Copy, Debug, Default)]
pub struct Use {
  pub processor: u64,
  pub crystal: u64,
  pub receiving: u64,
  pub sending: u64,
}

pub struct Chip {
  pub now: u64,
  /// The processor stands still that long (writing flash).
  pub stall: u64,
  pub dma: Vec<Dma>,
  /// Why the chip restarts, if it does.
  pub restart: Option<&'static str>,
  /// Anything a real board would suffer from in silence.
  pub problems: Vec<String>,
  pub used: Use,
  pub millivolts: u32,
  pub usb: Usb,
  /// Frames that this chip sends.
  pub sent: Vec<Frame>,
  secrets: Vec<u8>,
  regs: HashMap<u32, u32>,
  events: [u32; 64],
  enabled: [u32; 64],
  lines_changed: bool,
  due: Vec<(u64, Due)>,
  next: u64,
  radio: Radio,
  ports: [gpio::Port; 2],
  pressed: Vec<(Pin, Pin)>,
  rtc: simple::Rtc,
  random: u64,
  crystal: Option<u64>,
  slow_clock: bool,
  watchdog: Option<u32>,
  /// Switched itself off; was the USB plug in then?
  switched_off: Option<bool>,
}

impl Chip {
  pub fn new(id: u32) -> Self {
    let mut regs = HashMap::new();
    // As the bootloader leaves the permanent settings: reset pin, no NFC.
    regs.insert(0x1000_1200, 18);
    regs.insert(0x1000_1204, 18);
    regs.insert(0x1000_120C, 0xFFFF_FFFE);
    regs.insert(0x1000_0060, id);
    regs.insert(0x1000_0064, !id);
    Self {
      now: 0,
      stall: 0,
      dma: vec![],
      restart: None,
      problems: vec![],
      used: Use::default(),
      millivolts: 3900,
      usb: Usb::default(),
      sent: vec![],
      secrets: vec![0xFF; (FLASH_END - SECRETS) as usize],
      regs,
      events: [0; 64],
      enabled: [0; 64],
      lines_changed: false,
      due: vec![],
      next: u64::MAX,
      radio: Radio::default(),
      ports: Default::default(),
      pressed: vec![],
      rtc: simple::Rtc::default(),
      random: u64::from(id) << 32 | 0x9E37_79B9,
      crystal: None,
      slow_clock: false,
      watchdog: None,
      switched_off: None,
    }
  }

  /// After a reset: what is in flash, the keys held down and the plug stay.
  pub fn restarted(&self, by: &str) -> Self {
    let mut new = Self::new(self.reg(0x1000_0060));
    new.now = self.now;
    new.secrets.clone_from(&self.secrets);
    new.problems.clone_from(&self.problems);
    new.pressed.clone_from(&self.pressed);
    new.used = self.used;
    new.millivolts = self.millivolts;
    new.random = self.random;
    new.set_plug(self.usb.plugged);
    let why = match by {
      "watchdog" => 2,
      "software" => 4,
      "woken" => 1 << 16,
      _ => 0,
    };
    new.regs.insert(0x4000_0400, self.reg(0x4000_0400) | why);
    new.bootloader(if by == "power" { 0 } else { self.reg(KEPT) });
    // A reset by software leaves the watchdog running.
    if by == "software"
      && let Some(count) = self.watchdog
    {
      new.watchdog = Some(count);
      for at in [0x504, 0x508, 0x50C] {
        let at = 0x4001_0000 + at;
        new.regs.insert(at, self.reg(at));
      }
      for due in &self.due {
        if matches!(due.1, Due::Watchdog(_)) {
          new.at(due.0, due.1);
        }
      }
    }
    new
  }

  /// What the bootloader does before the program starts (version 0.6.0, as on
  /// the real boards): it waits for a second click on reset, unless the
  /// program left it a value that says no, or that asks for its drive.
  fn bootloader(&mut self, kept: u32) {
    let known = [0x57, 0x6D].contains(&kept);
    // It forgets them once it knows them.
    self.regs.insert(KEPT, if known { 0 } else { kept });
    self.stall = if known { 5 * MS } else { 500 * MS };
  }

  /// As if older firmware had started the watchdog with this time.
  pub fn old_watchdog(&mut self, seconds: u32) {
    self.regs.insert(0x4001_0504, seconds * 32_768);
  }

  pub fn secrets(&self) -> &[u8] {
    &self.secrets[..(SECRETS_END - SECRETS) as usize]
  }

  /// The value that the bootloader looks for after a restart.
  pub fn wants_bootloader(&self) -> bool {
    self.reg(KEPT) == 0x57
  }

  /// Only its pins and the USB plug still work.
  pub fn is_off(&self) -> bool {
    self.switched_off.is_some()
  }

  /// Something that starts it again has happened.
  pub fn wakes(&self) -> bool {
    let plug = self.switched_off == Some(false) && self.usb.plugged;
    plug || self.detects()
  }

  fn switch_off(&mut self) {
    self.used = self.used_so_far();
    self.crystal = None;
    self.switched_off = Some(self.usb.plugged);
  }

  pub fn erase_secrets(&mut self) {
    self.secrets.fill(0xFF);
  }

  /// When something will happen by itself.
  pub fn next(&self) -> u64 {
    self.next.min(self.rtc_next())
  }

  /// Lets everything happen that is due by now.
  pub fn catch_up(&mut self) {
    self.rtc_catch_up();
    while self.next <= self.now {
      let due = |d: &(u64, Due)| d.0 == self.next;
      let Some(i) = self.due.iter().position(due) else {
        break;
      };
      let (at, what) = self.due.remove(i);
      self.next = self.due.iter().map(|d| d.0).min().unwrap_or(u64::MAX);
      match what {
        Due::Event(who, event) => self.event(who, event),
        Due::Radio(turn) => self.radio_step(turn),
        Due::FrameStart(id) => self.frame_start(id),
        Due::FrameEnd(id) => self.frame_end(id, at),
        Due::Sampled => self.sampled(),
        Due::Watchdog(turn) => {
          if self.watchdog == Some(turn) {
            self.restart = Some("watchdog");
          }
        }
      }
    }
  }

  /// The interrupts that ask for attention, if that may have changed.
  pub fn changed_lines(&mut self) -> Option<u64> {
    std::mem::take(&mut self.lines_changed).then(|| self.lines())
  }

  pub fn lines(&self) -> u64 {
    let both = self.events.iter().zip(&self.enabled);
    both.enumerate().fold(0, |lines, (n, (event, on))| {
      lines | u64::from(event & on != 0) << n
    })
  }

  fn at(&mut self, when: u64, what: Due) {
    self.due.push((when, what));
    self.next = self.next.min(when);
  }

  fn after(&mut self, wait: u64, what: Due) {
    self.at(self.now + wait, what);
  }

  fn event(&mut self, who: usize, event: u32) {
    self.events[who] |= 1 << event;
    self.lines_changed = true;
  }

  fn reg(&self, at: u32) -> u32 {
    self.regs.get(&at).copied().unwrap_or(0)
  }

  fn problem(&mut self, what: impl Into<String>) {
    let what = what.into();
    if !self.problems.contains(&what) {
      self.problems.push(what);
    }
  }

  fn draw(&mut self) -> u64 {
    self.random ^= self.random << 13;
    self.random ^= self.random >> 7;
    self.random ^= self.random << 17;
    self.random
  }
}
