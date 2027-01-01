//! What the left middle thumb opens, and where.

use embassy_time::{Duration, Instant};

use crate::grid::{Device, Key, Saved};
use crate::host::System;
use crate::place::{Here, News, Where};

const START: Instant = Instant::from_secs(100);

fn after(s: u64) -> Instant {
  START + Duration::from_secs(s)
}

fn opens(place: &Where) -> Option<Device> {
  place.opens(System::Mac)
}

#[test]
fn the_choices_on_the_flash() {
  for bits in 0..=255 {
    let saved = Saved::from_bits(bits);
    assert_eq!(saved.bits(), bits & Saved::MASK);
  }
  // The flash of before: an iPhone.
  assert_eq!(Saved::from_bits(2).touch, Device::Phone);
}

#[test]
fn iphone_ipad_and_mac() {
  let mut place = Where::new(Device::Phone);
  assert_eq!(opens(&place), Some(Device::Phone));
  place.key(Key::Open(Device::PadSideways));
  assert_eq!(opens(&place), Some(Device::PadSideways));
  place.hear(News::Here(Here::Mac), START);
  assert_eq!(opens(&place), None);
  // On the Mac by mistake.
  place.key(Key::Open(Device::Phone));
  assert_eq!((opens(&place), place.touch()), (None, Device::PadSideways));
  // The Mac sleeps and wakes up.
  place.hear(News::Reset, after(10));
  place.hear(News::Here(Here::Mac), after(12));
  place.look(after(100));
  assert_eq!(opens(&place), None);
  // A hub with its own power, now in the iPad.
  place.hear(News::Reset, after(200));
  assert_eq!(place.until(), after(205));
  place.look(after(204));
  assert_eq!(opens(&place), None);
  place.look(after(205));
  assert_eq!(opens(&place), Some(Device::PadSideways));
}

#[test]
fn remote_desktop() {
  let mut place = Where::new(Device::PadSideways);
  for s in [0, 2, 4] {
    place.hear(News::Here(Here::Front), after(s));
    assert_eq!(opens(&place), None);
  }
  place.hear(News::Here(Here::Left), after(5));
  assert_eq!(opens(&place), Some(Device::PadSideways));
  // It crashed.
  place.hear(News::Here(Here::Front), after(6));
  place.look(after(10));
  assert_eq!(opens(&place), None);
  place.look(after(11));
  assert_eq!(opens(&place), Some(Device::PadSideways));
  assert_eq!(place.until(), Instant::MAX);
}

#[test]
fn chosen_by_hand() {
  let mut place = Where::new(Device::Pad);
  place.key(Key::Mac);
  assert_eq!(opens(&place), None);
  place.key(Key::Open(Device::Pad));
  assert_eq!(opens(&place), Some(Device::Pad));
  place.key(Key::Open(Device::Desk));
  assert_eq!(opens(&place), Some(Device::Desk));
  assert_eq!(place.touch(), Device::Pad);
  // Somewhere else now.
  place.hear(News::Here(Here::Mac), START);
  assert_eq!(opens(&place), None);
  // On the Mac it stays, however often the Mac says it.
  place.key(Key::Open(Device::Desk));
  place.hear(News::Here(Here::Mac), after(2));
  assert_eq!(opens(&place), Some(Device::Desk));
  let other = Where::new(Device::Phone);
  assert_eq!(other.opens(System::Windows), Some(Device::Desk));
}
