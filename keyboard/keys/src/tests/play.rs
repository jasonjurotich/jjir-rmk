//! Presses keys on RMK's real keyboard task and writes down what comes out.

use std::boxed::Box;
use std::cell::RefCell;
use std::format;
use std::string::String;
use std::vec::Vec;

use embassy_futures::select::{select, select3};
use embassy_time::{Duration, Instant, Timer};
use rmk::channel::USB_REPORT_CHANNEL;
use rmk::config::PositionalConfig;
use rmk::core_traits::Runnable;
use rmk::event::{
  ActionEvent, EventSubscriber, KeyboardEvent, SubscribableEvent,
  publish_event_async,
};
use rmk::hid::Report;
use rmk::keyboard::Keyboard;
use rmk::keymap::{KeyMap, KeymapData};
use rmk::types::action::Action;

/// Everything the computer got, one line per report, with its time in ms.
pub type Log = RefCell<Vec<(u64, String)>>;

/// Row, column as seen from above, and the thumbs as `T0` to `T5`.
pub type Pos = (u8, u8);
pub const fn thumb(n: u8) -> Pos {
  (3, 3 + n)
}

pub async fn press(at: Pos) {
  publish_event_async(KeyboardEvent::key(at.0, at.1, true)).await;
}
pub async fn release(at: Pos) {
  publish_event_async(KeyboardEvent::key(at.0, at.1, false)).await;
}
pub async fn ms(n: u64) {
  Timer::after(Duration::from_millis(n)).await;
}
pub async fn tap(at: Pos) {
  press(at).await;
  ms(20).await;
  release(at).await;
  ms(20).await;
}

fn line(report: Report) -> String {
  match report {
    Report::KeyboardReport(r) => {
      let mut keys: Vec<u8> =
        r.keycodes.iter().copied().filter(|k| *k != 0).collect();
      keys.sort();
      format!("mods {:02x} keys {keys:02x?}", r.modifier)
    }
    Report::MouseReport(r) => format!(
      "mouse {:02x} {} {} {} {}",
      r.buttons,
      r.x.signum(),
      r.y.signum(),
      r.wheel.signum(),
      r.pan.signum()
    ),
    Report::MediaKeyboardReport(r) => {
      format!("media {:x}", { r.usage_id })
    }
    _ => String::from("other"),
  }
}

/// Runs `scenario` on a keyboard that just started. Returns the log.
pub fn play(scenario: impl AsyncFnOnce(&Log)) -> Vec<(u64, String)> {
  rmk::test_support::test_block_on(async {
    rmk::state::set_usb_state(rmk::types::connection::UsbState::Configured);
    let data = Box::leak(Box::new(KeymapData::new(crate::keymap::KEYMAP)));
    let behavior = Box::leak(Box::new(crate::behavior::config()));
    let place = Box::leak(Box::new(PositionalConfig::default()));
    let keymap = Box::leak(Box::new(KeyMap::new(data, behavior, place).await));
    let mut keyboard = Keyboard::new(keymap);
    let log = Log::default();
    let now = || Instant::now().as_millis();
    let reports = async {
      loop {
        let report = USB_REPORT_CHANNEL.receive().await;
        log.borrow_mut().push((now(), line(report)));
      }
    };
    let mut actions = ActionEvent::subscriber();
    let midi = async {
      loop {
        let event = actions.next_event().await;
        if let Action::User(code) = event.action {
          let pressed = event.keyboard_event.pressed;
          let key = midi::Key::from_code(code);
          log
            .borrow_mut()
            .push((now(), format!("midi {key:?} {pressed}")));
        }
      }
    };
    select(select3(keyboard.run(), reports, midi), async {
      scenario(&log).await;
      ms(20).await;
    })
    .await;
    log.into_inner()
  })
}

/// Only what was sent, without the times.
pub fn lines(log: &[(u64, String)]) -> Vec<&str> {
  log.iter().map(|(_, l)| l.as_str()).collect()
}
