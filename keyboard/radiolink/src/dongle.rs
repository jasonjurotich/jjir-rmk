//! The dongle's side: one `DonglePeer` per half. It only ever answers.

use crate::frame::{Frame, Kind};
use crate::{Event, Outbox, accept};

pub struct DonglePeer {
  net: u32,
  id: u8,
  epoch: Option<u32>,
  /// The half used the session, so an `Open` for it is a late copy.
  used: bool,
  out: Outbox,
  expected: u8,
}

impl DonglePeer {
  pub const fn new(net: u32, id: u8) -> Self {
    Self {
      net,
      id,
      epoch: None,
      used: false,
      out: Outbox::new(),
      expected: 0,
    }
  }

  pub fn is_up(&self) -> bool {
    self.epoch.is_some()
  }

  pub fn is_from_half(&self, frame: &Frame) -> bool {
    !frame.from_dongle && frame.net == self.net && frame.half == self.id
  }

  /// Whether `frame` belongs to the session that is open now.
  pub fn is_current(&self, frame: &Frame) -> bool {
    self.epoch == Some(frame.epoch)
  }

  /// Whether `load` would take bytes now.
  pub fn can_load(&self) -> bool {
    self.is_up() && self.out.is_empty()
  }

  /// Queues bytes for the next reply and returns how many were taken: 0 while
  /// the last ones are unacknowledged or the half is not connected.
  pub fn load(&mut self, data: &[u8]) -> usize {
    if self.is_up() { self.out.load(data) } else { 0 }
  }

  /// Handles a request (see `is_from_half`), which must then get `reply`.
  /// `room`: bytes the stream can take now; a frame that does not fit is not
  /// acknowledged, so the half sends it again.
  pub fn on_request<'a>(
    &mut self,
    frame: &Frame<'a>,
    room: usize,
  ) -> Event<'a> {
    if !self.is_from_half(frame) {
      return Event::None;
    }
    match frame.kind {
      Kind::Open if self.epoch == Some(frame.epoch) => Event::None,
      Kind::Open => {
        self.epoch = Some(frame.epoch);
        self.used = false;
        self.out = Outbox::new();
        self.expected = 0;
        Event::Reset
      }
      Kind::Data if self.epoch == Some(frame.epoch) => {
        self.used = true;
        self.out.acked(frame.ack);
        accept(&mut self.expected, frame, room)
      }
      Kind::Data | Kind::Unknown => Event::None,
    }
  }

  /// The answer to `request`.
  pub fn reply(&self, request: &Frame) -> Frame<'_> {
    let known = self.epoch == Some(request.epoch);
    let kind = match request.kind {
      _ if !known => Kind::Unknown,
      Kind::Open if !self.used => Kind::Open,
      _ => Kind::Data,
    };
    Frame {
      net: self.net,
      half: self.id,
      from_dongle: true,
      kind,
      epoch: request.epoch,
      seq: self.out.seq,
      ack: self.expected,
      payload: if kind == Kind::Data {
        self.out.payload()
      } else {
        &[]
      },
    }
  }

  /// The half has been silent too long: forget it. Its keys must be released.
  pub fn drop_session(&mut self) {
    *self = Self::new(self.net, self.id);
  }
}
