//! Pins of the halves, read from the ZMK build that runs today (zephyr.dts).

use embassy_nrf::gpio::{self, Input, Output};
use embassy_nrf::mode::Async;
use embassy_nrf::{Peripherals, bind_interrupts, peripherals, radio, saadc};
use keys::{COLS, ROWS};

bind_interrupts!(pub struct Irqs {
  RADIO => radio::InterruptHandler<peripherals::RADIO>;
  SAADC => saadc::InterruptHandler;
  GPIOTE =>
    gpio::InterruptHandler<peripherals::P0_22>,
    gpio::InterruptHandler<peripherals::P0_24>,
    gpio::InterruptHandler<peripherals::P1_00>,
    gpio::InterruptHandler<peripherals::P0_11>;
});

/// Port and number of the same pins, for `sleep`.
pub const ROW_PINS: [(usize, usize); ROWS] =
  [(0, 22), (0, 24), (1, 0), (0, 11)];
pub const COL_PINS: [(usize, usize); COLS] =
  [(0, 31), (0, 29), (0, 2), (1, 15), (1, 13), (1, 11)];

pub struct KeyPins {
  pub rows: [Input<'static, Async>; ROWS],
  pub cols: [Output<'static>; COLS],
}

/// The row and column pins of a half, in the order of the left one.
#[macro_export]
macro_rules! key_pins {
  ($p:ident) => {{
    use embassy_nrf::gpio::{Input, Level, Output, OutputDrive, Pull};
    let row = Pull::Down;
    let (low, drive) = (Level::Low, OutputDrive::Standard);
    $crate::board::KeyPins {
      rows: [
        Input::new_async($p.P0_22, $crate::board::Irqs, row),
        Input::new_async($p.P0_24, $crate::board::Irqs, row),
        Input::new_async($p.P1_00, $crate::board::Irqs, row),
        Input::new_async($p.P0_11, $crate::board::Irqs, row),
      ],
      cols: [
        Output::new($p.P0_31, low, drive),
        Output::new($p.P0_29, low, drive),
        Output::new($p.P0_02, low, drive),
        Output::new($p.P1_15, low, drive),
        Output::new($p.P1_13, low, drive),
        Output::new($p.P1_11, low, drive),
      ],
    }
  }};
}

/// Erases the pair secrets, then starts the bootloader, whose drive appears
/// on the computer: that is the sign that it worked, and ready for the real
/// firmware.
pub fn unpair(p: Peripherals) -> ! {
  use embedded_storage::nor_flash::NorFlash;
  let mut flash = embassy_nrf::nvmc::Nvmc::new(p.NVMC);
  let end = crate::SECRETS + seclink::store::SIZE;
  if flash.erase(crate::SECRETS, end).is_ok() {
    rmk::boot::jump_to_bootloader();
  }
  // No drive: it did not work.
  loop {
    cortex_m::asm::wfe();
  }
}
