//! The USB-MIDI port of the dongle: key events in, packets out, and the
//! answers about battery and link. Generic over the port, for the tests.

use core::cell::RefCell;

use embassy_futures::join::join4;
use embassy_futures::select::select;
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer, with_timeout};
use midi::outbox::{Outbox, TRANSFER};
use midi::packet;
use midi::sysex::{self, Health, Reader, Reply, Request};
use midi::{Key, Midi};
use rmk::event::{ActionEvent, EventSubscriber, SubscribableEvent};
use rmk::types::action::Action;

use crate::place::{self, News};
use crate::status::Status;

#[allow(async_fn_in_trait)]
pub trait Output {
  /// False if the computer is not there.
  async fn write(&mut self, data: &[u8]) -> bool;
}

#[allow(async_fn_in_trait)]
pub trait Input {
  /// `None` if the computer is not there.
  async fn read(&mut self, buf: &mut [u8; TRANSFER]) -> Option<usize>;
}

/// A computer that takes longer than this is not listening.
const WRITE: Duration = Duration::from_millis(100);
const RETRY: Duration = Duration::from_millis(100);

/// `health` tells how the board is doing. `order` gets the requests that are for
/// the board itself.
pub async fn run(
  mut output: impl Output,
  mut input: impl Input,
  status: &Status,
  health: impl Fn() -> Health,
  order: impl Fn(Request) -> Option<Reply>,
) -> ! {
  let state = RefCell::new((Midi::new(), Outbox::new()));
  let to_send = Signal::<NoopRawMutex, ()>::new();
  let changed = Signal::<NoopRawMutex, ()>::new();
  let now = || Instant::now().as_millis() as u32;

  // Must never wait for anything else: RMK waits for it with every key.
  let keys = async {
    let mut actions = ActionEvent::subscriber();
    loop {
      let event = actions.next_event().await;
      let Action::User(code) = event.action else {
        continue;
      };
      let Some(key) = Key::from_code(code) else {
        continue;
      };
      let (midi, outbox) = &mut *state.borrow_mut();
      midi.key(key, event.keyboard_event.pressed, now(), &mut |m| {
        outbox.push(packet::message(m));
      });
      to_send.signal(());
      changed.signal(());
    }
  };

  let legato = async {
    loop {
      let next = state.borrow().0.next_tick(now());
      match next {
        Some(ms) => {
          let time = Timer::after(Duration::from_millis(u64::from(ms)));
          select(time, changed.wait()).await;
        }
        None => changed.wait().await,
      }
      let (midi, outbox) = &mut *state.borrow_mut();
      midi.tick(now(), &mut |m| outbox.push(packet::message(m)));
      to_send.signal(());
    }
  };

  let answers = async {
    let mut reader = Reader::default();
    let mut buf = [0; TRANSFER];
    loop {
      let Some(n) = input.read(&mut buf).await else {
        reader = Reader::default();
        Timer::after(RETRY).await;
        continue;
      };
      for bytes in buf[..n].as_chunks::<4>().0 {
        let reply = match reader.packet(*bytes) {
          Some(Request::Battery) => sysex::battery(&status.halves()),
          Some(Request::Link) => {
            let now = Instant::now().as_secs() as u32;
            sysex::link(&status.halves(), now)
          }
          Some(Request::Journal(page)) => status.journal_page(page),
          Some(Request::Thumb) => sysex::thumb(place::thumb()),
          Some(Request::Here(here)) => {
            place::tell(News::Here(here));
            continue;
          }
          Some(Request::Stack) => sysex::health(&health()),
          Some(
            request @ (Request::Flash
            | Request::Nap
            | Request::Freeze
            | Request::Picture
            | Request::Strength(_)),
          ) => {
            let Some(reply) = order(request) else {
              continue;
            };
            reply
          }
          None => continue,
        };
        let outbox = &mut state.borrow_mut().1;
        packet::sysex(reply.as_bytes()).for_each(|p| outbox.push(p));
        to_send.signal(());
      }
    }
  };

  let sender = async {
    let mut buf = [0; TRANSFER];
    loop {
      let n = state.borrow_mut().1.next(&mut buf);
      if n == 0 {
        to_send.wait().await;
        continue;
      }
      let written = with_timeout(WRITE, output.write(&buf[..n])).await;
      if written == Ok(true) {
        state.borrow_mut().1.sent();
      } else {
        state.borrow_mut().1.failed();
        Timer::after(RETRY).await;
      }
    }
  };

  join4(keys, legato, answers, sender).await.0
}
