//! What the processor sees at the addresses of the peripherals.

use zmu_cortex_m::bus::Bus;
use zmu_cortex_m::core::fault::Fault;

use super::*;

const PERIPHERALS: std::ops::Range<u32> = 0x4000_0000..0x4004_0000;
const GPIO: std::ops::Range<u32> = 0x5000_0000..0x5000_1000;
const INFO: std::ops::Range<u32> = 0x1000_0000..0x1000_2000;
const SECRET_FLASH: std::ops::Range<u32> = SECRETS..FLASH_END;
const RESET: u32 = 0xE000_ED0C;

impl Chip {
  fn read(&mut self, at: u32) -> u32 {
    if SECRET_FLASH.contains(&at) {
      let i = (at - SECRETS) as usize;
      let Some(word) = self.secrets[i..].first_chunk() else {
        return 0;
      };
      return u32::from_le_bytes(*word);
    }
    if INFO.contains(&at) {
      return self.regs.get(&at).copied().unwrap_or(0xFFFF_FFFF);
    }
    if GPIO.contains(&at) {
      return self.gpio_read(at & 0xFFF);
    }
    if at == RESET {
      return 0xFA05_0000;
    }
    if !PERIPHERALS.contains(&at) {
      return self.reg(at);
    }
    let (who, offset) = split(at);
    match (who, offset) {
      (_, 0x100..0x180) => self.events[who] >> ((offset - 0x100) / 4) & 1,
      (_, 0x300 | 0x304 | 0x308) => self.enabled[who],
      (RADIO, 0x400 | 0x550) => self.radio_read(offset),
      (RTC1, 0x504) => self.rtc_counter(),
      (CLOCK, 0x418) => u32::from(self.slow_clock) << 16,
      (RNG, 0x508) => self.draw() as u32 & 0xFF,
      (NVMC, 0x400) => 1,
      (WDT, 0x400) => u32::from(self.watchdog.is_some()),
      _ => self.reg(at),
    }
  }

  fn write(&mut self, at: u32, value: u32) {
    if SECRET_FLASH.contains(&at) {
      return self.flash_write(at, value);
    }
    if INFO.contains(&at) {
      return self.problem(format!("permanent setting {at:#x} = {value:#x}"));
    }
    if GPIO.contains(&at) {
      return self.gpio_write(at & 0xFFF, value);
    }
    // Why it restarted: stays until written back.
    if at == 0x4000_0400 {
      let left = self.reg(at) & !value;
      self.regs.insert(at, left);
      return;
    }
    if at == 0x4000_0500 && value == 1 {
      return self.switch_off();
    }
    if at == RESET {
      if value & 4 != 0 {
        self.restart = Some("software");
      }
      return;
    }
    if !PERIPHERALS.contains(&at) {
      self.regs.insert(at, value);
      return;
    }
    let (who, offset) = split(at);
    match (who, offset) {
      (_, 0x100..0x180) => {
        let event = 1 << ((offset - 0x100) / 4);
        if value == 0 {
          self.events[who] &= !event;
        }
        self.lines_changed = true;
        if who == RNG && value == 0 {
          self.after(120 * US, Due::Event(RNG, 0));
        }
      }
      (_, 0x300) => self.enable(who, value),
      (_, 0x304) => self.enable(who, self.enabled[who] | value),
      (_, 0x308) => self.enable(who, self.enabled[who] & !value),
      (RADIO, _) => {
        self.regs.insert(at, value);
        self.radio_write(offset, value);
      }
      (USBD, _) => self.usb_write(offset, value),
      _ => {
        self.regs.insert(at, value);
        self.simple_write(who, offset, value);
      }
    }
  }

  fn enable(&mut self, who: usize, events: u32) {
    self.enabled[who] = events;
    if who == RTC1 {
      self.rtc_plan();
    }
    self.lines_changed = true;
  }

  fn flash_write(&mut self, at: u32, value: u32) {
    if self.reg(0x4001_E504) != 1 || at >= SECRETS_END {
      return self.problem(format!("flash write at {at:#x}"));
    }
    self.stall += 41 * US;
    let i = (at - SECRETS) as usize;
    for (old, new) in self.secrets[i..].iter_mut().zip(value.to_le_bytes()) {
      // Writing only clears bits.
      if *old & new != new {
        self.restart = Some("flash written twice");
      }
      *old &= new;
    }
  }

  pub(super) fn flash_erase(&mut self, at: u32) {
    let allowed = (SECRETS..SECRETS_END).contains(&at);
    if self.reg(0x4001_E504) != 2 || !allowed || at % 4096 != 0 {
      return self.problem(format!("flash erase at {at:#x}"));
    }
    self.stall += 85 * MS;
    let i = (at - SECRETS) as usize;
    self.secrets[i..i + 4096].fill(0xFF);
  }
}

fn split(at: u32) -> (usize, u32) {
  ((at >> 12 & 0x3F) as usize, at & 0xFFF)
}

/// The chip, as the processor holds it. It belongs to the board.
pub struct OnBus(pub std::rc::Rc<std::cell::RefCell<Chip>>);

impl Bus for OnBus {
  fn read32(&mut self, at: u32) -> Result<u32, Fault> {
    Ok(self.0.borrow_mut().read(at))
  }
  fn read16(&self, at: u32) -> Result<u16, Fault> {
    let word = self.0.borrow_mut().read(at & !3);
    Ok((word >> (8 * (at & 2))) as u16)
  }
  fn read8(&self, at: u32) -> Result<u8, Fault> {
    let word = self.0.borrow_mut().read(at & !3);
    Ok((word >> (8 * (at & 3))) as u8)
  }
  fn write32(&mut self, at: u32, value: u32) -> Result<(), Fault> {
    self.0.borrow_mut().write(at, value);
    Ok(())
  }
  fn write16(&mut self, _: u32, _: u16) -> Result<(), Fault> {
    Err(Fault::DAccViol)
  }
  fn write8(&mut self, _: u32, _: u8) -> Result<(), Fault> {
    Err(Fault::DAccViol)
  }
  fn in_range(&self, at: u32) -> bool {
    SECRET_FLASH.contains(&at)
      || INFO.contains(&at)
      || (0x4000_0000..0x6000_0000).contains(&at)
      || at == RESET
  }
}
