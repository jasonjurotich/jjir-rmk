//! Keys of the test half: it presses 15 keys one after the other, ten per
//! second, without anybody touching it. The test dongle makes only notes of
//! them, so nothing is ever typed on the computer.

use embassy_time::{Duration, Ticker, Timer};
use rmk::event::{KeyboardEvent, publish_event_async};
use seclink::wire::Wire;

const PERIOD: Duration = Duration::from_millis(100);
const DOWN: Duration = Duration::from_millis(40);

pub async fn run(app: &Wire) -> ! {
  loop {
    app.next_connection(None).await;
    Timer::after_secs(1).await;
    let mut ticker = Ticker::every(PERIOD);
    while app.is_up() {
      for n in 0..15 {
        ticker.next().await;
        let (row, col) = (n / 5, 1 + n % 5);
        publish_event_async(KeyboardEvent::key(row, col, true)).await;
        Timer::after(DOWN).await;
        publish_event_async(KeyboardEvent::key(row, col, false)).await;
      }
    }
  }
}
