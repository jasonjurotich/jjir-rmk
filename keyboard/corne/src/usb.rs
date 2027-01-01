//! The USB port: keyboard, mouse and MIDI on the dongle, only MIDI on the test
//! half.

use embassy_nrf::peripherals::USBD;
use embassy_nrf::usb::vbus_detect::{self, HardwareVbusDetect};
use embassy_nrf::usb::{self, Driver};
use embassy_nrf::{Peri, bind_interrupts, pac, peripherals};
use embassy_usb::class::hid::device::{self as hid, HidWriter};
use embassy_usb::class::hid::{HidBootProtocol, HidSubclass};
use embassy_usb::class::midi::device::{
  MidiClass, MidiClassConfig, MidiClassState, Receiver, Sender,
};
use embassy_usb::{Builder, UsbDevice};
use keys::midi_port::{Input, Output};
use keys::pointer::{self, Screen};
use midi::outbox::TRANSFER;
use rmk::config::DeviceConfig;
use rmk::usb::UsbTransport;
use static_cell::StaticCell;

use crate::listening::Listening;

bind_interrupts!(struct Irqs {
  USBD => usb::InterruptHandler<peripherals::USBD>;
  CLOCK_POWER => vbus_detect::InterruptHandler;
});

pub type UsbDriver = Listening<Driver<'static, HardwareVbusDetect>>;

pub struct MidiOut(Sender<'static, UsbDriver>);
impl Output for MidiOut {
  async fn write(&mut self, data: &[u8]) -> bool {
    self.0.write_packet(data).await.is_ok()
  }
}

pub struct MidiIn(Receiver<'static, UsbDriver>);
impl Input for MidiIn {
  async fn read(&mut self, buf: &mut [u8; TRANSFER]) -> Option<usize> {
    self.0.read_packet(buf).await.ok()
  }
}

pub struct Exact(HidWriter<'static, UsbDriver, { pointer::REPORT }>);
impl Screen for Exact {
  async fn write(&mut self, report: &[u8; pointer::REPORT]) {
    let _ = self.0.write(report).await;
  }
}

/// The mouse for exact places, on its own interface.
fn exact(builder: &mut Builder<'static, UsbDriver>) -> Exact {
  static STATE: StaticCell<hid::State<'static>> = StaticCell::new();
  let config = hid::Config {
    report_descriptor: pointer::DESCRIPTION,
    interface_name: None,
    request_handler: None,
    poll_ms: 1,
    max_packet_size: 8,
    hid_subclass: HidSubclass::No,
    hid_boot_protocol: HidBootProtocol::None,
  };
  let state = STATE.init(hid::State::new());
  Exact(HidWriter::new(builder, state, config))
}

/// The number of the chip: stable, and different on each board.
fn chip() -> [u8; 8] {
  let ficr = pac::FICR;
  let id = u64::from(ficr.deviceid(1).read()) << 32
    | u64::from(ficr.deviceid(0).read());
  id.to_be_bytes()
}

/// The same 16 digits that the bootloader shows.
fn digits() -> [u8; 16] {
  let id = u64::from_be_bytes(chip());
  core::array::from_fn(|n| {
    let digit = (id >> (60 - 4 * n)) as u8 & 15;
    digit + if digit < 10 { b'0' } else { b'A' - 10 }
  })
}

fn midi(
  builder: &mut Builder<'static, UsbDriver>,
  name: &'static str,
) -> (MidiOut, MidiIn) {
  static STATE: StaticCell<MidiClassState<'static>> = StaticCell::new();
  static NAMES: StaticCell<[Option<&'static str>; 1]> = StaticCell::new();
  let names = NAMES.init([Some(name)]);
  let mut config = MidiClassConfig::default();
  config.interface_name = Some(name);
  config.in_jack_names = names;
  config.out_jack_names = names;
  let state = STATE.init_with(MidiClassState::new);
  let class = MidiClass::new_with_names(builder, state, config);
  let (Some(output), Some(input)) = class.split() else {
    panic!("MIDI without endpoints");
  };
  (MidiOut(output), MidiIn(input))
}

fn driver(usb: Peri<'static, USBD>) -> UsbDriver {
  Listening(Driver::new(usb, Irqs, HardwareVbusDetect::new(Irqs)))
}

// Not inlined: its large temporaries must not stay in the task.
#[inline(never)]
pub fn keyboard(
  usb: Peri<'static, USBD>,
) -> (UsbTransport<'static, UsbDriver>, MidiOut, MidiIn, Exact) {
  let mut serial = rmk::config::build_serial_number(&chip());
  if cfg!(feature = "test-pair") {
    serial.clear();
    for digit in digits() {
      let _ = serial.push(char::from(digit));
    }
  }
  let device = DeviceConfig {
    manufacturer: "JJIR",
    product_name: crate::NAME,
    serial_number: serial,
    ..Default::default()
  };
  let mut builder = UsbTransport::builder(driver(usb), device);
  let (output, input) = midi(builder.usb_builder(), crate::MIDI_NAME);
  let exact = exact(builder.usb_builder());
  (builder.build(), output, input, exact)
}

/// The port of the test half: it only listens to the Mac.
#[inline(never)]
pub fn test_half(
  usb: Peri<'static, USBD>,
) -> (UsbDevice<'static, UsbDriver>, MidiOut, MidiIn) {
  static SERIAL: StaticCell<[u8; 16]> = StaticCell::new();
  static CONFIG: StaticCell<[u8; 256]> = StaticCell::new();
  static BOS: StaticCell<[u8; 64]> = StaticCell::new();
  static CONTROL: StaticCell<[u8; 64]> = StaticCell::new();
  let mut about = embassy_usb::Config::new(0x4C4B, 0x4644);
  about.manufacturer = Some("JJIR");
  about.product = Some("Corne TEST half");
  about.serial_number = core::str::from_utf8(SERIAL.init(digits())).ok();
  let mut builder = Builder::new(
    driver(usb),
    about,
    CONFIG.init([0; 256]),
    BOS.init([0; 64]),
    &mut [],
    CONTROL.init([0; 64]),
  );
  let (output, input) = midi(&mut builder, "Corne TEST half MIDI");
  (builder.build(), output, input)
}
