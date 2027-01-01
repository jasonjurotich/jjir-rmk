//! The dongle's end of the link to one half.

use embassy_futures::poll_once;
use embassy_futures::select::{Either, select, select3};
use rmk::event::{
  EventSubscriber, KeyboardEvent, KeyboardEventSource, SubscribableEvent,
  publish_event_async,
};
use rmk::split::PeripheralMatrixConfig;
use rmk::split::central::run_peripheral_manager;
use seclink::wire::{DonglePort, Wire};

use crate::status::Status;
use crate::{COLS, ROWS};

type Held = [[bool; COLS]; ROWS];

/// Hands the key events of `half` to RMK while it is connected. When it is
/// gone, releases every key that it still held: RMK itself takes a half for
/// connected for ever, and the key would stay pressed.
pub async fn run(half: usize, app: &Wire, status: &Status) -> ! {
  // Every event must be read by all subscribers before RMK can publish more,
  // so this one is read at all times.
  let mut events = KeyboardEvent::subscriber();
  let mut held = Held::default();
  let mut last = None;
  loop {
    let unread = async {
      loop {
        events.next_event().await;
      }
    };
    let connection = match select(app.next_connection(last), unread).await {
      Either::First(connection) => connection,
      Either::Second(never) => never,
    };
    last = Some(connection.number());

    let place = PeripheralMatrixConfig {
      rows: ROWS as u8,
      cols: COLS as u8,
      row_offset: 0,
      col_offset: (half * COLS) as u8,
    };
    let watch = async {
      loop {
        let event = events.next_event().await;
        if note(&mut held, half, event) {
          status.pressed(half);
        }
      }
      #[allow(unreachable_code)]
      ()
    };
    let manager = run_peripheral_manager(half, DonglePort(connection), place);
    select3(connection.closed(), manager, watch).await;
    // What the half still managed to say.
    while let core::task::Poll::Ready(event) = poll_once(events.next_event()) {
      note(&mut held, half, event);
    }

    let release = async {
      for (row, keys) in held.iter_mut().enumerate() {
        for (col, key) in keys.iter_mut().enumerate() {
          if core::mem::take(key) {
            let (row, col) = (row as u8, (half * COLS + col) as u8);
            publish_event_async(KeyboardEvent::key(row, col, false)).await;
          }
        }
      }
    };
    let unread = async {
      loop {
        events.next_event().await;
      }
      #[allow(unreachable_code)]
      ()
    };
    select(release, unread).await;
  }
}

/// True if it is a key press of this half.
fn note(held: &mut Held, half: usize, event: KeyboardEvent) -> bool {
  if let KeyboardEventSource::Key(at) = event.source
    && let Some(col) = usize::from(at.col).checked_sub(half * COLS)
    && let Some(keys) = held.get_mut(usize::from(at.row))
    && let Some(key) = keys.get_mut(col)
  {
    *key = event.pressed;
    return event.pressed;
  }
  false
}
