//! What a computer does with a USB device.

use crate::World;
use crate::chip::MS;

/// What the device says about itself.
#[derive(Debug, Default)]
pub struct Device {
  pub vendor: u16,
  pub product: u16,
  pub names: Vec<String>,
  pub configuration: Vec<u8>,
  /// Interface number, and what its keyboard-like reports look like.
  pub reports: Vec<(u8, Vec<u8>)>,
}

/// One endpoint, as the device describes it.
#[derive(Clone, Copy, Debug)]
pub struct Endpoint {
  pub interface: u8,
  pub class: u8,
  pub subclass: u8,
  /// Bit 7: towards the computer.
  pub address: u8,
  pub size: u16,
}

impl Device {
  pub fn endpoints(&self) -> Vec<Endpoint> {
    let mut all = vec![];
    let (mut interface, mut class, mut subclass) = (0, 0, 0);
    let mut rest = &self.configuration[..];
    while let [length, kind, ..] = *rest {
      let part = &rest[..usize::from(length)];
      match kind {
        4 => (interface, class, subclass) = (part[2], part[5], part[6]),
        5 => all.push(Endpoint {
          interface,
          class,
          subclass,
          address: part[2],
          size: u16::from_le_bytes([part[4], part[5]]),
        }),
        _ => {}
      }
      rest = &rest[usize::from(length)..];
    }
    all
  }
}

/// They ask in different ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
  Mac,
  Windows,
  Linux,
}

impl World {
  /// Plugs a board into the computer, which gets to know it.
  pub fn plug(&mut self, i: usize) -> Device {
    self.boards[i].chip.borrow_mut().set_plug(true);
    let shown =
      self.wait(2000 * MS, |w| w.boards[i].chip.borrow().usb_connected());
    assert!(shown.is_some(), "the device does not show itself");
    self.run(50 * MS);
    self.boards[i].chip.borrow_mut().usb_reset();
    self.run(20 * MS);
    self.set(i, [0, 5, 7, 0, 0, 0, 0, 0]);
    let about = self.get(i, 0x0100, 0, 18);
    match self.system {
      System::Mac => drop(self.get(i, 0x0302, 0x0409, 2)),
      System::Windows => drop(self.get(i, 0x0200, 0, 255)),
      System::Linux => {}
    }
    let configuration = self.get(i, 0x0200, 0, 9);
    let length = u16::from_le_bytes([configuration[2], configuration[3]]);
    let configuration = self.get(i, 0x0200, 0, length);
    assert_eq!(configuration.len(), usize::from(length));
    let mut device = Device {
      vendor: u16::from_le_bytes([about[8], about[9]]),
      product: u16::from_le_bytes([about[10], about[11]]),
      configuration,
      ..Device::default()
    };
    for n in 1..=8 {
      if let Some(name) = self.control(i, get(0x0300 | n, 0x0409, 255), &[]) {
        let (wide, _) = name[2..].as_chunks();
        let wide: Vec<u16> =
          wide.iter().map(|c| u16::from_le_bytes(*c)).collect();
        device.names.push(String::from_utf16_lossy(&wide));
      }
    }
    self.set(i, [0, 9, device.configuration[5], 0, 0, 0, 0, 0]);
    for ep in device.endpoints() {
      if ep.class == 3 && ep.address & 0x80 != 0 {
        self.control(i, [0x21, 0x0A, 0, 0, ep.interface, 0, 0, 0], &[]);
        let mut ask = get(0x2200, u16::from(ep.interface), 1024);
        ask[0] = 0x81;
        let report = self.control(i, ask, &[]).expect("report description");
        device.reports.push((ep.interface, report));
      }
    }
    self.boards[i].chip.borrow_mut().usb.polling = true;
    self.run(20 * MS);
    device
  }

  fn get(&mut self, i: usize, what: u16, index: u16, length: u16) -> Vec<u8> {
    let answer = self.control(i, get(what, index, length), &[]);
    answer.unwrap_or_else(|| panic!("no description {what:#x}"))
  }

  fn set(&mut self, i: usize, setup: [u8; 8]) {
    let done = self.control(i, setup, &[]);
    assert!(done.is_some(), "{setup:x?} refused");
  }

  /// A control transfer. `None`: the device refused it.
  pub fn control(
    &mut self,
    i: usize,
    setup: [u8; 8],
    out: &[u8],
  ) -> Option<Vec<u8>> {
    let chip = |w: &Self| w.boards[i].chip.clone();
    chip(self).borrow_mut().usb_setup(setup);
    let mut answer = vec![];
    let mut out = out.chunks(64);
    let mut next = out.next();
    for _ in 0..5000 {
      self.run(100 * crate::chip::US);
      let chip = chip(self);
      let mut chip = chip.borrow_mut();
      if let Some(part) = next
        && chip.usb_give(0, part)
      {
        next = out.next();
      }
      if let Some(part) = chip.usb_take_control() {
        answer.extend(part);
      }
      if chip.usb.stalled {
        return None;
      }
      if chip.usb.status_done {
        return Some(answer);
      }
    }
    panic!("no answer to {setup:x?}, only {answer:x?}");
  }

  /// Sends a packet to an endpoint; waits until the device takes it.
  pub fn give(&mut self, i: usize, ep: usize, data: &[u8]) {
    for _ in 0..1000 {
      if self.boards[i].chip.borrow_mut().usb_give(ep, data) {
        return;
      }
      self.run(MS);
    }
    panic!("endpoint {ep} takes nothing");
  }

  /// The packets that arrived at the computer since the last call.
  pub fn taken(&mut self, i: usize) -> Vec<(u64, usize, Vec<u8>)> {
    std::mem::take(&mut self.boards[i].chip.borrow_mut().usb.taken)
  }
}

fn get(what: u16, index: u16, length: u16) -> [u8; 8] {
  let [w0, w1] = what.to_le_bytes();
  let [i0, i1] = index.to_le_bytes();
  let [l0, l1] = length.to_le_bytes();
  [0x80, 6, w0, w1, i0, i1, l0, l1]
}
