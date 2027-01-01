//! The half's side: it starts every exchange.

use crate::frame::{Frame, Kind};
use crate::{Event, Outbox, accept};

pub struct Half {
  net: u32,
  id: u8,
  epoch: u32,
  up: bool,
  out: Outbox,
  expected: u8,
}

impl Half {
  /// `epoch`: a random number, so an old session is never mistaken for this one.
  pub const fn new(net: u32, id: u8, epoch: u32) -> Self {
    Self {
      net,
      id,
      epoch,
      up: false,
      out: Outbox::new(),
      expected: 0,
    }
  }

  pub fn is_up(&self) -> bool {
    self.up
  }

  /// True while bytes wait for an ack: exchange again now, do not sleep.
  pub fn is_busy(&self) -> bool {
    !self.up || !self.out.is_empty()
  }

  /// Whether `load` would take bytes now.
  pub fn can_load(&self) -> bool {
    self.up && self.out.is_empty()
  }

  /// Queues up to one frame of bytes and returns how many were taken: 0 while
  /// the last one is unacknowledged or the session is not open.
  pub fn load(&mut self, data: &[u8]) -> usize {
    if self.up { self.out.load(data) } else { 0 }
  }

  /// The frame to send now. With nothing queued it asks the dongle for news.
  pub fn request(&self) -> Frame<'_> {
    Frame {
      net: self.net,
      half: self.id,
      from_dongle: false,
      kind: if self.up { Kind::Data } else { Kind::Open },
      epoch: self.epoch,
      seq: self.out.seq,
      ack: self.expected,
      payload: if self.up { self.out.payload() } else { &[] },
    }
  }

  /// Whether `frame` is a dongle's answer to this half's current session.
  pub fn is_reply(&self, frame: &Frame) -> bool {
    frame.from_dongle
      && frame.net == self.net
      && frame.half == self.id
      && frame.epoch == self.epoch
      && (self.up || frame.kind == Kind::Open)
  }

  /// Handles a reply (see `is_reply`). `room`: bytes the stream can take now.
  /// `new_epoch`: random, used if the dongle lost the session.
  pub fn on_reply<'a>(
    &mut self,
    frame: &Frame<'a>,
    room: usize,
    new_epoch: u32,
  ) -> Event<'a> {
    if !self.is_reply(frame) {
      return Event::None;
    }
    match frame.kind {
      Kind::Open if !self.up => {
        self.up = true;
        self.out = Outbox::new();
        self.expected = 0;
        Event::Reset
      }
      // A late copy of the answer that opened this session.
      Kind::Open => Event::None,
      Kind::Unknown => {
        self.close(new_epoch);
        Event::Reset
      }
      Kind::Data => {
        self.out.acked(frame.ack);
        accept(&mut self.expected, frame, room)
      }
    }
  }

  /// No reply came for so long that the caller gives the session up.
  pub fn give_up(&mut self, new_epoch: u32) {
    if self.up {
      self.close(new_epoch);
    }
  }

  #[cfg(test)]
  pub(crate) fn epoch_for_test(&self) -> u32 {
    self.epoch
  }

  fn close(&mut self, new_epoch: u32) {
    self.up = false;
    self.epoch = new_epoch;
    self.out = Outbox::new();
    self.expected = 0;
  }
}
