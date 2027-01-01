//! The dongle: always listening, answers each half at once.

use embassy_time::{Duration, Instant, with_timeout};
use radiolink::{DonglePeer, Event, Frame, MAX_FRAME, MAX_PAYLOAD};
use seclink::wire::Wire;

use crate::{CHANNELS, Radio};

/// A half reports at least every second, so after this it is off or away. As
/// long as ZMK waits; a weak signal has gaps of a second or two.
const GONE: Duration = Duration::from_millis(4000);
/// With no half connected and nobody heard for this long, the dongle tries the
/// next channel. It is longer than a half needs to try all of them.
const DWELL: Duration = Duration::from_millis(700);
/// Anyone can send an `Open`, so it does not replace a session whose half
/// proved itself (with a sealed frame, at least every second) this recently.
const IN_USE: Duration = Duration::from_millis(1500);
/// A session without any proof yet keeps its place only for the time that a
/// key exchange needs, or a stranger could occupy it for ever.
const UNPROVEN: Duration = Duration::from_millis(2000);
/// How often the checks below run when nothing is heard. Each time, a frame
/// that is just arriving is lost, so not too often.
const LOOK: Duration = Duration::from_millis(100);

/// Told about the radio side of each half, for the diagnostics.
pub trait Listener {
  fn heard(&self, _half: usize, _strength: u8) {}
  fn connected(&self, _half: usize) {}
  fn disconnected(&self, _half: usize) {}
}

impl Listener for () {}

pub struct Dongle<'a, L> {
  pub net: u32,
  /// One per half, in the order of their numbers.
  pub wires: [&'a Wire; 2],
  pub listener: L,
}

impl<L: Listener> Dongle<'_, L> {
  pub async fn run(self, mut radio: impl Radio) -> ! {
    let mut peers =
      [DonglePeer::new(self.net, 0), DonglePeer::new(self.net, 1)];
    let mut heard = [Instant::now(); 2];
    let mut opened = heard;
    let mut last_heard = Instant::now();
    let mut channel = 0;
    let mut buf = [0; MAX_FRAME];
    radio.tune(channel);

    loop {
      let received = with_timeout(LOOK, radio.receive(&mut buf)).await;

      for i in 0..2 {
        let end = heard[i].elapsed() > GONE || self.wires[i].restart_wanted();
        if peers[i].is_up() && end {
          peers[i].drop_session();
          self.wires[i].bring_down();
          self.listener.disconnected(i);
        }
      }
      let Ok(n) = received else {
        if !peers.iter().any(DonglePeer::is_up) && last_heard.elapsed() > DWELL
        {
          last_heard = Instant::now();
          channel = (channel + 1) % CHANNELS;
          radio.tune(channel);
        }
        continue;
      };

      let Some(frame) = Frame::decode(&buf[..n]) else {
        continue;
      };
      let Some(i) = peers.iter().position(|p| p.is_from_half(&frame)) else {
        continue;
      };
      let (peer, wire) = (&mut peers[i], self.wires[i]);
      let current = peer.is_current(&frame);
      let in_use = match wire.proven() {
        Some(proven) => proven.elapsed() < IN_USE,
        None => opened[i].elapsed() < UNPROVEN,
      };
      if peer.is_up() && !current && in_use {
        continue;
      }
      last_heard = Instant::now();
      if current || !peer.is_up() {
        heard[i] = last_heard;
      }
      self.listener.heard(i, radio.strength());
      match peer.on_request(&frame, wire.room()) {
        Event::Data(data) => {
          wire.deliver(data);
        }
        Event::Reset => {
          heard[i] = last_heard;
          opened[i] = last_heard;
          wire.bring_up();
          self.listener.connected(i);
        }
        Event::None => {}
      }
      if peer.can_load() {
        let mut bytes = [0; MAX_PAYLOAD];
        let n = wire.collect(&mut bytes);
        peer.load(&bytes[..n]);
      }
      let mut answer = [0; MAX_FRAME];
      let n = peer.reply(&frame).encode(&mut answer);
      // On a busy channel the answer is lost and the half asks again.
      radio.transmit(&answer[..n]).await;
    }
  }
}
