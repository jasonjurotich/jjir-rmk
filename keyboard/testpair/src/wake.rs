//! How long a half needs to wake up, until its program runs. A key that is up
//! again by then is lost.

use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::boards::Role;
use crate::health::Health;
use crate::{Result, port};

/// Turns the half off (it wakes at once), then asks how long it has been
/// running. What is missing is the time it was off and starting.
pub fn times(count: u32) -> Result<()> {
  // The first contact with the MIDI system of the Mac takes a second.
  drop(port::listen(Role::Half)?);
  for _ in 0..count {
    let start = Instant::now();
    port::send(Role::Half, 9)?;
    // Its port must be gone and back; the counter goes round after 64 s.
    sleep(Duration::from_secs(6));
    let health = Health::ask(Role::Half)?;
    let answered = start.elapsed();
    if !health.woken {
      return Err("it did not sleep".into());
    }
    // `send` waits 0.1 s after the question.
    let missing = answered.as_secs_f64() - 0.1 - health.running();
    println!("runs {:.0} ms after the order to sleep", 1000.0 * missing);
  }
  Ok(())
}
