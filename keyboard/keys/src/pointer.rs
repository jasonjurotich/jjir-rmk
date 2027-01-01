//! The second mouse of the dongle: X and Y are places on the screen, so the
//! pointer of an iPhone or iPad is there at once (AssistiveTouch must be on).
//! It has a USB interface of its own next to the usual mouse; on the iPhone
//! both click (measured).

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_time::{Duration, Timer, with_timeout};
use rmk::event::{KeyboardEvent, publish_event_async};
use rmk::types::keycode::HidKeyCode;

use crate::host::{self, System};

/// The far edge of the screen, in both directions.
pub const FULL: u16 = 32767;
pub const REPORT: usize = 6;
/// iOS sees the pointer arrive before it clicks.
const SETTLE: Duration = Duration::from_millis(40);
const CLICK: Duration = Duration::from_millis(40);
/// The same place twice did nothing on the iPhone after scrolling (that iOS
/// ignores an unchanged place is a guess). So the pointer first goes beside it,
/// by this much, for this long.
const BESIDE: u16 = FULL / 100;
const NOTICED: Duration = Duration::from_millis(20);
/// Before and after a button goes down for a drag.
const GRIP: Duration = Duration::from_millis(80);
const STEPS: i32 = 12;
const STEP: Duration = Duration::from_millis(12);
/// Between keys of the keyboard.
const KEY: Duration = Duration::from_millis(15);
/// Until the program for pictures takes the mouse; on Windows it starts first.
const APPEARS: Duration = Duration::from_millis(900);
/// Without a computer that listens, nothing is kept for later.
const PATIENCE: Duration = Duration::from_millis(100);

/// Buttons, X, Y, wheel (always 0: some systems want one).
pub const DESCRIPTION: &[u8] = &[
  0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, // Generic Desktop, Mouse
  0x09, 0x01, 0xA1, 0x00, // Pointer
  0x05, 0x09, 0x19, 0x01, 0x29, 0x03, // three buttons
  0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x03, 0x81, 0x02, //
  0x75, 0x05, 0x95, 0x01, 0x81, 0x03, // five empty bits
  0x05, 0x01, 0x09, 0x30, 0x09, 0x31, // X and Y, absolute
  0x15, 0x00, 0x26, 0xFF, 0x7F, 0x35, 0x00, 0x46, 0xFF, 0x7F, //
  0x75, 0x10, 0x95, 0x02, 0x81, 0x02, //
  0x09, 0x38, 0x15, 0x81, 0x25, 0x7F, // wheel, relative
  0x35, 0x00, 0x45, 0x00, 0x75, 0x08, 0x95, 0x01, 0x81, 0x06, //
  0xC0, 0xC0,
];

/// 0 to `FULL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
  pub x: u16,
  pub y: u16,
}

/// The bits of the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Button {
  Left = 1,
  Right = 2,
  Middle = 4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
  Go(Place),
  Click(Place, Button, u8),
  /// With the usual mouse: where the pointer is, which nobody here knows.
  Here(Button, u8),
  Drag(Place, Place),
  /// A picture of this area, with the program of the computer.
  Shot(Place, Place),
  /// Of the window in front; the Mac takes the one at this place.
  Window(Place),
}

impl Place {
  fn report(self, buttons: u8) -> [u8; REPORT] {
    let ([xl, xh], [yl, yh]) = (self.x.to_le_bytes(), self.y.to_le_bytes());
    [buttons, xl, xh, yl, yh, 0]
  }

  fn beside(self) -> Self {
    let beside = |n: u16| n.checked_sub(BESIDE).unwrap_or(n + BESIDE);
    Self {
      x: beside(self.x),
      y: beside(self.y),
    }
  }

  /// Part `n` of `of` of the way.
  fn towards(self, to: Self, n: i32, of: i32) -> Self {
    let part = |a: u16, b: u16| {
      let (a, b) = (i32::from(a), i32::from(b));
      (a + (b - a) * n / of) as u16
    };
    Self {
      x: part(self.x, to.x),
      y: part(self.y, to.y),
    }
  }
}

static ACTS: Channel<CriticalSectionRawMutex, Act, 4> = Channel::new();

/// Never waits: RMK waits for whoever calls this, with every key.
pub fn go(act: Act) {
  let _ = ACTS.try_send(act);
}

#[allow(async_fn_in_trait)] // only used here and in the dongle
pub trait Screen {
  async fn write(&mut self, report: &[u8; REPORT]);
}

/// The screen, and the place that it was told last.
struct Pointer<S> {
  screen: S,
  last: Option<Place>,
}

async fn send(to: &mut Pointer<impl Screen>, at: Place, buttons: u8) {
  let report = at.report(buttons);
  let _ = with_timeout(PATIENCE, to.screen.write(&report)).await;
  to.last = Some(at);
}

/// Goes there without a button, so that the computer sees it move.
async fn arrive(screen: &mut Pointer<impl Screen>, at: Place) {
  if screen.last == Some(at) {
    send(screen, at.beside(), 0).await;
    Timer::after(NOTICED).await;
  }
  send(screen, at, 0).await;
}

async fn click(
  screen: &mut Pointer<impl Screen>,
  at: Place,
  button: Button,
  times: u8,
) {
  arrive(screen, at).await;
  for _ in 0..times {
    Timer::after(SETTLE).await;
    send(screen, at, button as u8).await;
    Timer::after(CLICK).await;
    send(screen, at, 0).await;
  }
}

/// In steps: many programs want to see the pointer move.
async fn drag(screen: &mut Pointer<impl Screen>, from: Place, to: Place) {
  arrive(screen, from).await;
  Timer::after(GRIP).await;
  send(screen, from, 1).await;
  Timer::after(GRIP).await;
  for n in 1..=STEPS {
    send(screen, from.towards(to, n, STEPS), 1).await;
    Timer::after(STEP).await;
  }
  Timer::after(GRIP).await;
  send(screen, to, 0).await;
}

/// Presses the keys of the usual keyboard, then releases them.
async fn chord(keys: &[HidKeyCode]) {
  for key in keys {
    publish_event_async(KeyboardEvent::keycode(*key, true)).await;
    Timer::after(KEY).await;
  }
  for key in keys.iter().rev() {
    publish_event_async(KeyboardEvent::keycode(*key, false)).await;
    Timer::after(KEY).await;
  }
}

/// Windows puts it on the clipboard, the Mac on the desktop.
async fn picture(screen: &mut Pointer<impl Screen>, from: Place, to: Place) {
  use HidKeyCode::*;
  let system = host::now();
  match system {
    System::Mac => chord(&[LGui, LShift, Kc4]).await,
    System::Linux => chord(&[PrintScreen]).await,
    System::Windows | System::Unknown => chord(&[LGui, LShift, S]).await,
  }
  Timer::after(APPEARS).await;
  drag(screen, from, to).await;
  if system == System::Linux {
    Timer::after(GRIP).await;
    chord(&[Enter]).await;
  }
}

async fn window(screen: &mut Pointer<impl Screen>, at: Place) {
  use HidKeyCode::*;
  if host::now() != System::Mac {
    return chord(&[LAlt, PrintScreen]).await;
  }
  chord(&[LGui, LShift, Kc4]).await;
  Timer::after(APPEARS).await;
  chord(&[Space]).await;
  Timer::after(GRIP).await;
  click(screen, at, Button::Left, 1).await;
}

pub async fn run(screen: impl Screen) {
  let screen = &mut Pointer { screen, last: None };
  loop {
    match ACTS.receive().await {
      Act::Go(at) => arrive(screen, at).await,
      Act::Click(at, button, times) => click(screen, at, button, times).await,
      Act::Here(button, times) => {
        let key = match button {
          Button::Left => HidKeyCode::MouseBtn1,
          Button::Right => HidKeyCode::MouseBtn2,
          Button::Middle => HidKeyCode::MouseBtn3,
        };
        for _ in 0..times {
          chord(&[key]).await;
          Timer::after(CLICK).await;
        }
      }
      Act::Drag(from, to) => drag(screen, from, to).await,
      Act::Shot(from, to) => picture(screen, from, to).await,
      Act::Window(at) => window(screen, at).await,
    }
  }
}
