//! Measures the battery of a half and tells the dongle through RMK.

use embassy_futures::select::select;
use embassy_nrf::Peri;
use embassy_nrf::peripherals::SAADC;
use embassy_nrf::saadc::{
  ChannelConfig, Config, Gain, Saadc, Time, VddhDiv5Input,
};
use embassy_time::{Duration, Timer};
use rmk::event::{BatteryStatusEvent, publish_event};
use rmk::types::battery::{BatteryStatus, ChargeState};
use seclink::wire::Wire;

use crate::board::Irqs;

const EVERY: Duration = Duration::from_secs(60);
const SAMPLES: i32 = 8;

async fn millivolts(adc: &mut Peri<'static, SAADC>) -> u32 {
  // The battery is on VDDH; the chip measures a fifth of it. With this gain
  // 1200 mV fill the 12 bits.
  let mut channel = ChannelConfig::single_ended(VddhDiv5Input);
  channel.gain = Gain::Gain1_2;
  channel.time = Time::_40US;
  // Made anew each time: dropping it turns the converter off.
  let mut adc = Saadc::new(adc.reborrow(), Irqs, Config::default(), [channel]);
  adc.calibrate().await;
  let mut sum = 0;
  for _ in 0..SAMPLES {
    let mut value = [0; 1];
    adc.sample(&mut value).await;
    sum += i32::from(value[0].max(0));
  }
  (sum / SAMPLES * 5 * 1200 / 4096) as u32
}

/// Every minute, and shortly after each new connection, because the dongle
/// may have restarted and know nothing.
pub async fn run(mut adc: Peri<'static, SAADC>, app: &Wire) -> ! {
  let mut last = None;
  let mut average = keys::battery::Average::default();
  loop {
    let measured = millivolts(&mut adc).await;
    let level = keys::battery::percent(average.add(measured));
    publish_event(BatteryStatusEvent(BatteryStatus::Available {
      charge_state: ChargeState::Unknown,
      level: Some(level),
    }));
    select(Timer::after(EVERY), async {
      last = Some(app.next_connection(last).await.number());
      Timer::after_secs(1).await;
    })
    .await;
  }
}
