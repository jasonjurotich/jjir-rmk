//! The radio in its 802.15.4 mode, by the state diagram of its manual.

use super::*;

/// One transmission on the air.
#[derive(Clone, Debug)]
pub struct Frame {
  pub id: u64,
  pub from: usize,
  pub channel: u32,
  /// dBm.
  pub power: i8,
  pub start: u64,
  pub end: u64,
  /// Length byte and contents, without the check sum.
  pub data: Vec<u8>,
  /// How it arrives.
  pub fate: Fate,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fate {
  #[default]
  Intact,
  Damaged,
  Lost,
}

const DISABLED: u32 = 0;
const RX_STARTING: u32 = 1;
const RX_IDLE: u32 = 2;
const RX: u32 = 3;
const RX_STOPPING: u32 = 4;
const TX_STARTING: u32 = 9;
const TX_IDLE: u32 = 10;
const TX: u32 = 11;
const TX_STOPPING: u32 = 12;

const EVENT_END: u32 = 3;
const EVENT_DISABLED: u32 = 4;
const EVENT_FRAME_START: u32 = 14;
const EVENT_CCA_IDLE: u32 = 17;
const EVENT_CCA_BUSY: u32 = 18;
const EVENT_TX_READY: u32 = 21;
const EVENT_RX_READY: u32 = 22;
const EVENT_PHY_END: u32 = 27;

/// 32 us per byte; preamble and start mark are 5 bytes.
const BYTE: u64 = 32 * US;

#[derive(Default)]
pub struct Radio {
  state: u32,
  /// Listens whether the channel is free, rather than for a frame.
  assessing: bool,
  since: u64,
  turn: u32,
  intact: bool,
  around: Vec<Frame>,
}

impl Radio {
  pub fn busy(&self) -> bool {
    self.state != DISABLED
  }
}

impl Chip {
  fn radio_reg(&self, offset: u32) -> u32 {
    self.reg(0x4000_1000 + offset)
  }

  fn short(&self, bit: u32) -> bool {
    self.radio_reg(0x200) >> bit & 1 != 0
  }

  fn go(&mut self, state: u32, then_after: Option<u64>) {
    let spent = self.now - self.radio.since;
    match self.radio.state {
      RX_STARTING | RX_IDLE | RX => self.used.receiving += spent,
      TX_STARTING | TX_IDLE | TX => self.used.sending += spent,
      _ => {}
    }
    self.radio.state = state;
    self.radio.since = self.now;
    self.radio.turn += 1;
    self.radio.assessing = false;
    if let Some(wait) = then_after {
      self.after(wait, Due::Radio(self.radio.turn));
    }
    if state != DISABLED && !self.crystal_runs() {
      self.problem("radio used without its crystal");
    }
  }

  pub(super) fn radio_read(&self, offset: u32) -> u32 {
    match offset {
      0x400 => u32::from(self.radio.intact),
      _ => self.radio.state,
    }
  }

  pub(super) fn radio_write(&mut self, offset: u32, value: u32) {
    match (offset, self.radio.state) {
      (0xFFC, _) if value & 1 == 0 => self.go(DISABLED, None),
      (0x00, DISABLED | RX_IDLE | RX) => self.go(TX_STARTING, Some(40 * US)),
      (0x04, DISABLED | TX_IDLE) => self.go(RX_STARTING, Some(140 * US)),
      (0x08, RX_IDLE) => self.go(RX, None),
      (0x08, TX_IDLE) => {
        let at = self.radio_reg(0x504);
        // The longest frame; `send` learns the real length.
        self.dma.push(Dma::Send { at, len: 128 });
      }
      (0x0C, RX) => self.go(RX_IDLE, None),
      (0x0C, TX) => self.go(TX_IDLE, None),
      (0x10, RX_STARTING | RX_IDLE | RX) => self.go(RX_STOPPING, Some(US)),
      (0x10, TX_STARTING | TX_IDLE | TX) => self.go(TX_STOPPING, Some(6 * US)),
      (0x10, DISABLED) => self.event(RADIO, EVENT_DISABLED),
      (0x2C, RX_IDLE) => {
        self.go(RX, Some(128 * US));
        self.radio.assessing = true;
      }
      (0x30, RX) if self.radio.assessing => self.go(RX_IDLE, None),
      // Nothing to stop or to start.
      (0x0C | 0x30, _) => {}
      (0x00..0x100, state) => {
        self.problem(format!("radio task {offset:#x} in state {state}"));
      }
      _ => {}
    }
  }

  pub(super) fn radio_step(&mut self, turn: u32) {
    if turn != self.radio.turn {
      return;
    }
    match self.radio.state {
      RX_STARTING => {
        self.go(RX_IDLE, None);
        self.event(RADIO, 0);
        self.event(RADIO, EVENT_RX_READY);
        if self.short(19) || self.short(0) {
          self.radio_write(0x08, 1);
        } else if self.short(11) {
          self.radio_write(0x2C, 1);
        }
      }
      RX if self.radio.assessing => {
        let busy = self.channel_busy();
        self.go(RX_IDLE, None);
        if busy {
          self.event(RADIO, EVENT_CCA_BUSY);
          if self.short(13) {
            self.radio_write(0x10, 1);
          }
        } else {
          self.event(RADIO, EVENT_CCA_IDLE);
          if self.short(12) {
            self.radio_write(0x00, 1);
          }
        }
      }
      TX_STARTING => {
        self.go(TX_IDLE, None);
        self.event(RADIO, 0);
        self.event(RADIO, EVENT_TX_READY);
        if self.short(18) || self.short(0) {
          self.radio_write(0x08, 1);
        }
      }
      TX => {
        self.go(TX_IDLE, None);
        self.phy_end();
      }
      RX_STOPPING | TX_STOPPING => {
        self.go(DISABLED, None);
        self.event(RADIO, EVENT_DISABLED);
      }
      _ => {}
    }
  }

  fn phy_end(&mut self) {
    self.event(RADIO, EVENT_END);
    self.event(RADIO, EVENT_PHY_END);
    if self.short(20) || self.short(1) {
      self.radio_write(0x10, 1);
    } else if self.short(21) {
      self.radio_write(0x08, 1);
    }
  }

  fn channel(&self) -> u32 {
    self.radio_reg(0x508) & 0x7F
  }

  fn channel_busy(&self) -> bool {
    let channel = self.channel();
    let heard = |f: &Frame| {
      f.channel == channel && f.start < self.now && f.end > self.radio.since
    };
    self.radio.around.iter().any(heard)
  }

  /// `data`: what is in memory at the packet address.
  pub fn send(&mut self, mut data: Vec<u8>) {
    let length = data[0];
    if !(3..=127).contains(&length) {
      self.problem(format!("frame of {length} bytes"));
    }
    data.truncate(usize::from(length).max(3) - 1);
    let airtime = (6 + u64::from(length)) * BYTE;
    self.go(TX, Some(airtime));
    self.sent.push(Frame {
      id: 0,
      from: 0,
      channel: self.channel(),
      power: self.radio_reg(0x50C) as u8 as i8,
      start: self.now,
      end: self.now + airtime,
      data,
      fate: Fate::Intact,
    });
  }

  /// Another board began to send.
  pub fn hear(&mut self, frame: Frame) {
    let old = self.now.saturating_sub(20 * MS);
    self.radio.around.retain(|f| f.end > old);
    self.at(frame.start + 6 * BYTE, Due::FrameStart(frame.id));
    self.at(frame.end, Due::FrameEnd(frame.id));
    self.radio.around.push(frame);
  }

  /// The length byte of a frame arrived.
  pub(super) fn frame_start(&mut self, id: u64) {
    let around = &self.radio.around;
    let Some(frame) = around.iter().find(|f| f.id == id) else {
      return;
    };
    if self.radio.state == RX
      && !self.radio.assessing
      && self.radio.since <= frame.start + 2 * BYTE
      && frame.channel == self.channel()
      && frame.fate != Fate::Lost
    {
      self.event(RADIO, EVENT_FRAME_START);
    }
  }

  pub(super) fn frame_end(&mut self, id: u64, _at: u64) {
    let around = &self.radio.around;
    let Some(frame) = around.iter().find(|f| f.id == id).cloned() else {
      return;
    };
    let clash = |f: &Frame| {
      f.id != id
        && f.channel == frame.channel
        && f.start < frame.end
        && f.end > frame.start
    };
    let clashed = around.iter().any(clash);
    let listening = self.radio.state == RX
      && !self.radio.assessing
      // Half of the preamble is enough.
      && self.radio.since <= frame.start + 2 * BYTE;
    if !listening || frame.channel != self.channel() || frame.fate == Fate::Lost
    {
      return;
    }
    self.radio.intact = !clashed && frame.fate == Fate::Intact;
    let mut data = frame.data;
    if !self.radio.intact {
      let i = self.draw() as usize % data.len();
      data[i] ^= 0x55;
      data[0] &= 0x7F;
    }
    // In place of the check sum: the strength, up from -93 dBm.
    data.push(50);
    let at = self.radio_reg(0x504);
    self.dma.push(Dma::Write { at, data });
    self.go(RX_IDLE, None);
    self.phy_end();
  }
}
