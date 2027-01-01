//! Pins, and keys that connect a column pin to a row pin.

use super::*;

/// Port and number.
pub type Pin = (usize, u32);

#[derive(Default)]
pub struct Port {
  out: u32,
  dir: u32,
  latch: u32,
  config: [u32; 32],
}

impl Port {
  fn sensing(&self, level: u32) -> u32 {
    let met = |pin: &u32| match self.config[*pin as usize] >> 16 & 3 {
      2 => level >> pin & 1 == 1,
      3 => level >> pin & 1 == 0,
      _ => false,
    };
    (0..32).filter(met).fold(0, |all, pin| all | 1 << pin)
  }
}

impl Chip {
  pub fn press(&mut self, row: Pin, col: Pin) {
    self.pressed.push((row, col));
    self.sense(None);
  }

  pub fn release(&mut self, row: Pin, col: Pin) {
    self.pressed.retain(|key| *key != (row, col));
    self.sense(None);
  }

  /// The level that a pin drives.
  pub fn output(&self, (port, pin): Pin) -> Option<bool> {
    let port = &self.ports[port];
    (port.dir >> pin & 1 == 1).then_some(port.out >> pin & 1 == 1)
  }

  fn level(&self, port: usize) -> u32 {
    let p = &self.ports[port];
    let lifted = |pin: &u32| p.config[*pin as usize] & 0xD == 0xC;
    let lifted = (0..32).filter(lifted).fold(0, |all, pin| all | 1 << pin);
    let driven = p.out & p.dir | lifted;
    let high = |(_, col): &&(Pin, Pin)| self.output(*col) == Some(true);
    let keys = self.pressed.iter().filter(high);
    keys
      .filter(|((at, _), _)| *at == port)
      .fold(driven, |all, ((_, pin), _)| all | 1 << pin)
  }

  /// A pin meets its condition now.
  pub(super) fn detects(&self) -> bool {
    (0..2).any(|n| self.ports[n].sensing(self.level(n)) != 0)
  }

  /// Latches the pins that meet their condition. A new PORT event comes when
  /// the first one does, or when some remain after `cleared`.
  fn sense(&mut self, cleared: Option<usize>) {
    for n in 0..2 {
      let met = self.ports[n].sensing(self.level(n));
      let port = &mut self.ports[n];
      let before = port.latch;
      port.latch |= met;
      if port.latch != 0 && (before == 0 || cleared == Some(n)) {
        self.event(GPIOTE, 31);
      }
    }
  }

  pub(super) fn gpio_read(&self, offset: u32) -> u32 {
    let (n, offset) = split(offset);
    let port = &self.ports[n];
    match offset {
      0x504 | 0x508 | 0x50C => port.out,
      0x510 => self.level(n),
      0x514 | 0x518 | 0x51C => port.dir,
      0x520 => port.latch,
      0x700..0x780 => port.config[(offset as usize - 0x700) / 4],
      _ => 0,
    }
  }

  pub(super) fn gpio_write(&mut self, offset: u32, value: u32) {
    let (n, offset) = split(offset);
    let port = &mut self.ports[n];
    let mut cleared = None;
    match offset {
      0x504 => port.out = value,
      0x508 => port.out |= value,
      0x50C => port.out &= !value,
      0x514 => port.dir = value,
      0x518 => port.dir |= value,
      0x51C => port.dir &= !value,
      0x520 => {
        port.latch &= !value;
        cleared = Some(n);
      }
      0x700..0x780 => {
        let pin = (offset - 0x700) / 4;
        port.config[pin as usize] = value;
        port.dir = port.dir & !(1 << pin) | (value & 1) << pin;
      }
      _ => {}
    }
    self.sense(cleared);
  }
}

fn split(offset: u32) -> (usize, u32) {
  if offset >= 0x800 {
    (1, offset - 0x300)
  } else {
    (0, offset)
  }
}
