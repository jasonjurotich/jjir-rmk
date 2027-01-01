//! The USB device part of the chip, and the wire to a computer.

use super::*;

#[derive(Default)]
pub struct Usb {
  pub plugged: bool,
  /// Packets that the computer has taken: time, endpoint, data.
  pub taken: Vec<(u64, usize, Vec<u8>)>,
  /// The computer asks the endpoints for data.
  pub polling: bool,
  pub stalled: bool,
  pub status_done: bool,
  /// The device asked the sleeping computer to wake up.
  pub woken: bool,
  loaded: [Option<Vec<u8>>; 8],
  /// Ready for a packet from the computer.
  pub ready_out: [bool; 8],
  coming: [Vec<u8>; 8],
}

const BASE: u32 = 0x4002_7000;
const EP0_DONE: u32 = 10;
const USB_EVENT: u32 = 22;
const EP0_SETUP: u32 = 23;
const EP_DATA: u32 = 24;

impl Chip {
  pub fn set_plug(&mut self, plugged: bool) {
    let was = std::mem::replace(&mut self.usb.plugged, plugged);
    self.regs.insert(0x4000_0438, if plugged { 3 } else { 0 });
    if plugged && !was {
      self.event(CLOCK, 7);
      self.event(CLOCK, 9);
    } else if was && !plugged {
      self.usb = Usb {
        taken: std::mem::take(&mut self.usb.taken),
        ..Usb::default()
      };
      self.event(CLOCK, 8);
    }
  }

  /// The device shows itself to the computer.
  pub fn usb_connected(&self) -> bool {
    self.usb.plugged
      && self.reg(BASE + 0x500) & 1 == 1
      && self.reg(BASE + 0x504) & 1 == 1
  }

  pub fn usb_reset(&mut self) {
    let taken = std::mem::take(&mut self.usb.taken);
    self.usb = Usb {
      plugged: true,
      taken,
      ..Usb::default()
    };
    self.regs.insert(BASE + 0x470, 0);
    self.event(USBD, 0);
  }

  /// The computer has been silent, or speaks again.
  pub fn usb_suspend(&mut self, suspend: bool) {
    self.usb.polling = !suspend;
    let cause = if suspend { 1 << 8 } else { 1 << 9 };
    let old = self.reg(BASE + 0x400);
    self.regs.insert(BASE + 0x400, old | cause);
    self.event(USBD, USB_EVENT);
  }

  pub fn usb_setup(&mut self, setup: [u8; 8]) {
    for (i, byte) in (0..).zip(setup) {
      self.regs.insert(BASE + 0x480 + 4 * i, u32::from(byte));
    }
    // The chip itself takes the number that the computer gives it.
    if setup[..2] == [0, 5] {
      self.regs.insert(BASE + 0x470, u32::from(setup[2]));
    }
    self.usb.stalled = false;
    self.usb.status_done = false;
    self.usb.loaded[0] = None;
    self.usb.ready_out[0] = false;
    self.event(USBD, EP0_SETUP);
  }

  /// The computer takes a packet of the control endpoint.
  pub fn usb_take_control(&mut self) -> Option<Vec<u8>> {
    let data = self.usb.loaded[0].take()?;
    self.event(USBD, EP0_DONE);
    // Short: data done, then status.
    if self.reg(BASE + 0x200) & 4 != 0 {
      self.usb.status_done = true;
    }
    Some(data)
  }

  /// The computer sends a packet; `false` if the device is not ready.
  pub fn usb_give(&mut self, ep: usize, data: &[u8]) -> bool {
    if !std::mem::take(&mut self.usb.ready_out[ep]) {
      return false;
    }
    self.usb.coming[ep] = data.to_vec();
    self
      .regs
      .insert(BASE + 0x4A0 + 4 * ep as u32, data.len() as u32);
    if ep == 0 {
      self.event(USBD, EP0_DONE);
    } else {
      self.data_status(1 << (16 + ep));
    }
    true
  }

  fn data_status(&mut self, bits: u32) {
    let old = self.reg(BASE + 0x46C);
    self.regs.insert(BASE + 0x46C, old | bits);
    self.event(USBD, EP_DATA);
  }

  /// Once per millisecond, the computer asks every endpoint.
  pub fn usb_poll(&mut self) {
    if !self.usb.polling {
      return;
    }
    let mut taken = 0;
    for ep in 1..8 {
      if let Some(data) = self.usb.loaded[ep].take() {
        self.usb.taken.push((self.now, ep, data));
        taken |= 1 << ep;
      }
    }
    if taken != 0 {
      self.data_status(taken);
    }
  }

  /// The data of a packet has been copied from memory.
  pub fn usb_loaded(&mut self, ep: usize, data: Vec<u8>) {
    if self.usb.loaded[ep].replace(data).is_some() && ep != 0 {
      self.problem(format!("USB packet overwritten on endpoint {ep}"));
    }
    self.event(USBD, 1);
    self.event(USBD, 2 + ep as u32);
  }

  pub(super) fn usb_write(&mut self, offset: u32, value: u32) {
    let at = BASE + offset;
    match offset {
      // Written ones clear.
      0x400 | 0x46C => {
        self.regs.insert(at, self.reg(at) & !value);
      }
      0x04..0x24 if offset % 4 == 0 => {
        let ep = (offset as usize - 4) / 4;
        let table = BASE + 0x600 + 0x14 * ep as u32;
        let (at, len) = (self.reg(table), self.reg(table + 4) as usize);
        if !(0x2000_0000..0x2004_0000).contains(&at) {
          self.problem(format!("USB data at {at:#x}"));
        }
        self.dma.push(Dma::UsbIn { ep, at, len });
      }
      0x28..0x48 => {
        let ep = (offset as usize - 0x28) / 4;
        let table = BASE + 0x700 + 0x14 * ep as u32;
        let (at, len) = (self.reg(table), self.reg(table + 4) as usize);
        let mut data = std::mem::take(&mut self.usb.coming[ep]);
        data.truncate(len);
        self.regs.insert(table + 8, data.len() as u32);
        self.dma.push(Dma::Write { at, data });
        self.usb.ready_out[ep] = ep != 0;
        self.event(USBD, 1);
        self.event(USBD, 12 + ep as u32);
        if ep == 0 && self.reg(BASE + 0x200) & 8 != 0 {
          self.usb.status_done = true;
        }
      }
      // Drives the wire: with "resume" before, that wakes the computer.
      0x58 => self.usb.woken |= self.reg(BASE + 0x508) & 0x1F == 1,
      // Awake again to signal: allowed a moment later.
      0x52C if value & 1 == 0 && self.reg(at) & 1 == 1 => {
        self.regs.insert(at, value);
        let cause = self.reg(BASE + 0x400);
        self.regs.insert(BASE + 0x400, cause | 1 << 10);
        self.after(100 * US, Due::Event(USBD, USB_EVENT));
      }
      0x4C => self.usb.ready_out[0] = true,
      0x50 => self.usb.status_done = true,
      0x54 => self.usb.stalled = true,
      0x4A4..0x4C0 => {
        self.regs.insert(at, 0);
        self.usb.ready_out[(offset as usize - 0x4A0) / 4] = true;
      }
      0x500 => {
        self.regs.insert(at, value);
        if value & 1 == 1 {
          self.regs.insert(BASE + 0x400, 1 << 11);
          self.after(100 * US, Due::Event(USBD, USB_EVENT));
        }
      }
      _ => {
        self.regs.insert(at, value);
      }
    }
  }
}
