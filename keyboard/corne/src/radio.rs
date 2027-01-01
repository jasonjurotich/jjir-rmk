//! The radio of the nRF52840 in its IEEE 802.15.4 mode.

use core::sync::atomic::Ordering;

use embassy_nrf::pac;
use embassy_nrf::radio::ieee802154::{Packet, Radio};

use crate::meter::{self, Count};
use crate::watch;

/// 2425, 2450, 2475 and 2480 MHz.
const CHANNELS: [u8; airlink::CHANNELS] = [15, 20, 25, 26];

pub struct BoardRadio {
  radio: Radio<'static>,
  packet: Packet,
  strength: u8,
  random: u32,
  resting: bool,
  power: i8,
}

/// dBm, the most the chip can do; three times the current of 0.
const MOST: i8 = 8;

/// `keys::strength::Strength`, and more to try out on the test boards.
fn dbm(level: u8) -> i8 {
  match level {
    1 => -8,
    2 => MOST,
    3 => 4,
    4 => -4,
    5 => -12,
    6 => -16,
    7 => -20,
    8 => -40,
    _ => 0,
  }
}

impl BoardRadio {
  /// `power` in dBm. `seed`: from the random generator, never 0.
  pub fn new(mut radio: Radio<'static>, power: i8, seed: u32) -> Self {
    radio.set_transmission_power(power);
    Self {
      radio,
      packet: Packet::new(),
      strength: 0,
      random: seed,
      resting: false,
      power,
    }
  }

  fn wake(&mut self) {
    watch::radio_alive();
    if self.resting {
      self.resting = false;
      crystal(true);
    }
  }
}

fn crystal(on: bool) {
  let clock = pac::CLOCK;
  if on {
    clock.events_hfclkstarted().write_value(0);
    clock.tasks_hfclkstart().write_value(1);
    while clock.events_hfclkstarted().read() == 0 {}
  } else {
    clock.tasks_hfclkstop().write_value(1);
  }
}

impl airlink::Radio for BoardRadio {
  async fn transmit(&mut self, frame: &[u8]) -> bool {
    self.wake();
    let _time = Count::new(&meter::SENDING);
    meter::one(&meter::REQUESTS);
    self.packet.copy_from_slice(frame);
    self.radio.try_send(&mut self.packet).await.is_ok()
  }

  async fn receive(&mut self, frame: &mut [u8; airlink::MAX_FRAME]) -> usize {
    self.wake();
    let _time = Count::new(&meter::RECEIVING);
    loop {
      pac::RADIO.events_framestart().write_value(0);
      let intact = self.radio.receive(&mut self.packet).await.is_ok();
      let n = usize::from(self.packet.len());
      if intact && n > 0 && n <= frame.len() {
        frame[..n].copy_from_slice(&self.packet);
        // The chip counts up from -93 dBm.
        meter::one(&meter::ANSWERS);
        self.strength = 93u8.saturating_sub(self.packet.lqi());
        return n;
      }
    }
  }

  /// The event comes with the length byte of a frame.
  fn arriving() -> bool {
    pac::RADIO.events_framestart().read() != 0
  }

  fn strength(&self) -> u8 {
    self.strength
  }

  fn tune(&mut self, channel: usize) {
    self.radio.set_channel(CHANNELS[channel % CHANNELS.len()]);
  }

  fn set_strength(&mut self, level: u8, again: bool) {
    meter::STRENGTH.store(level, Ordering::Relaxed);
    let power = if again { MOST } else { dbm(level) };
    if power != self.power {
      self.power = power;
      self.radio.set_transmission_power(power);
    }
  }

  /// Embassy leaves the receiver idling at several mA; this turns it and its
  /// crystal off.
  fn rest(&mut self) {
    if self.resting {
      return;
    }
    pac::RADIO.tasks_disable().write_value(1);
    while pac::RADIO.state().read().state() != pac::radio::vals::State::Disabled
    {
    }
    crystal(false);
    self.resting = true;
  }

  fn random(&mut self) -> u32 {
    self.random ^= self.random << 13;
    self.random ^= self.random >> 17;
    self.random ^= self.random << 5;
    self.random
  }
}
