//! Clock, counter, flash controller, converter and watchdog.

use super::*;

/// The 32.768 kHz counter that Embassy tells the time with.
#[derive(Default)]
pub struct Rtc {
  start: Option<u64>,
  /// The last tick whose events have happened.
  done: u64,
  /// The next tick with an event.
  next: Option<u64>,
}

const COUNTER: u64 = 1 << 24;

/// 64 MHz / 32768 Hz = 15625 / 8.
fn ticks(cycles: u64) -> u64 {
  cycles * 8 / 15625
}

impl Chip {
  fn rtc_ticks(&self) -> u64 {
    self.rtc.start.map_or(0, |start| ticks(self.now - start))
  }

  pub(super) fn rtc_counter(&self) -> u32 {
    (self.rtc_ticks() % COUNTER) as u32
  }

  pub(super) fn rtc_next(&self) -> u64 {
    match (self.rtc.start, self.rtc.next) {
      (Some(start), Some(tick)) => start + (tick * 15625).div_ceil(8),
      _ => u64::MAX,
    }
  }

  /// Overflow is event 1 at count 0; compare n is event 16 + n.
  pub(super) fn rtc_plan(&mut self) {
    let on = self.enabled[RTC1] | self.reg(0x4001_1340);
    let done = self.rtc.done;
    let next = |count: u64| {
      let wait = (count + COUNTER - done % COUNTER) % COUNTER;
      done + if wait == 0 { COUNTER } else { wait }
    };
    let compares = (0..4).filter(|n| on >> (16 + n) & 1 != 0);
    let mut all: Vec<u64> = compares
      .map(|n| next(u64::from(self.reg(0x4001_1540 + 4 * n)) % COUNTER))
      .collect();
    if on & 2 != 0 {
      all.push(next(0));
    }
    self.rtc.next = all.into_iter().min();
  }

  pub(super) fn rtc_catch_up(&mut self) {
    let now = self.rtc_ticks();
    while let Some(tick) = self.rtc.next
      && tick <= now
    {
      let count = (tick % COUNTER) as u32;
      if count == 0 {
        self.event(RTC1, 1);
      }
      for n in 0..4 {
        if self.reg(0x4001_1540 + 4 * n) == count {
          self.event(RTC1, 16 + n);
        }
      }
      self.rtc.done = tick;
      self.rtc_plan();
    }
    if self.rtc.done != now {
      self.rtc.done = now;
      self.rtc_plan();
    }
  }

  pub(super) fn simple_write(&mut self, who: usize, offset: u32, value: u32) {
    match (who, offset) {
      (CLOCK, 0x0) => {
        self.crystal.get_or_insert(self.now);
        self.after(360 * US, Due::Event(CLOCK, 0));
      }
      (CLOCK, 0x4) => {
        if let Some(since) = self.crystal.take() {
          self.used.crystal += self.now - since;
        }
        if self.radio.busy() {
          self.problem("crystal off while the radio works");
        }
      }
      // The slow clock: the counter runs at once, but the crystal is stable,
      // and says so, only after 0.25 s.
      (CLOCK, 0x8) => {
        self.slow_clock = true;
        let crystal = self.reg(0x4000_0518) & 3 == 1;
        let wait = if crystal { 250 * MS } else { MS };
        self.after(wait, Due::Event(CLOCK, 1));
      }
      (CLOCK, 0xC) => self.slow_clock = false,
      (CLOCK, 0x518) if self.slow_clock => {
        self.problem("slow clock changed while it runs");
      }
      (RTC1, 0x0) => self.rtc.start = Some(self.now),
      (RTC1, 0x8) => {
        self.rtc = Rtc {
          start: self.rtc.start.map(|_| self.now),
          ..Rtc::default()
        };
        self.rtc_plan();
      }
      (RTC1, 0x540..0x550) => self.rtc_plan(),
      (RNG, 0x0) => self.after(120 * US, Due::Event(RNG, 0)),
      (NVMC, 0x508) => self.flash_erase(value),
      (SAADC, 0x0) => self.after(5 * US, Due::Event(SAADC, 0)),
      (SAADC, 0x4) => self.after(50 * US, Due::Sampled),
      (SAADC, 0x8) => self.after(5 * US, Due::Event(SAADC, 5)),
      (SAADC, 0xC) => self.after(30 * US, Due::Event(SAADC, 4)),
      (WDT, 0x0) => self.feed(),
      (WDT, 0x600) if value == 0x6E52_4635 => self.feed(),
      _ => {}
    }
  }

  fn feed(&mut self) {
    let turn = self.watchdog.map_or(0, |n| n + 1);
    let wait = u64::from(self.reg(0x4001_0504)) * 15625 / 8;
    self.watchdog = Some(turn);
    self.after(wait, Due::Watchdog(turn));
  }

  pub(super) fn sampled(&mut self) {
    let saadc = 0x4000_7000;
    // Input VDDHDIV5; gain 1/2 against 0.6 V, 40 us, 12 bits.
    let input = self.reg(saadc + 0x510);
    let config = self.reg(saadc + 0x518);
    if input != 0xD || config >> 8 & 7 != 4 || self.reg(saadc + 0x5F0) != 2 {
      self.problem(format!("converter: input {input:#x}, {config:#x}"));
    }
    let value = (self.millivolts / 5 * 4096 / 1200) as u16;
    let at = self.reg(saadc + 0x62C);
    self.dma.push(Dma::Write {
      at,
      data: value.to_le_bytes().to_vec(),
    });
    for event in [1, 2, 3] {
      self.event(SAADC, event);
    }
  }

  pub fn crystal_runs(&self) -> bool {
    self.crystal.is_some()
  }

  /// `used` up to now.
  pub fn used_so_far(&self) -> Use {
    let mut used = self.used;
    used.crystal += self.crystal.map_or(0, |since| self.now - since);
    used
  }
}
