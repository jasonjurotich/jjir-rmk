mod attacks;
mod links;
mod weak;

use embassy_time::Duration;
const fn s(n: u64) -> Duration {
  Duration::from_secs(n)
}
