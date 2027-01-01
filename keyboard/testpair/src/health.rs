//! Stack use, and what costs the battery of a half.

use std::thread::sleep;
use std::time::Duration;

use crate::boards::Role;
use crate::{Result, port};

pub struct Health {
  /// Used, size.
  pub stack: [u32; 2],
  pub woken: bool,
  pub strength: u8,
  /// Now, processor, sending, receiving, requests, answers. They start again
  /// at 2^21.
  times: [u32; 6],
}

/// Data sheet at 3 V with the converter on, in uA: processor, sending at
/// 0 dBm, receiving.
const COST: [f64; 3] = [3300.0, 4800.0, 6000.0];
/// Units per second of each time.
const RATE: [f64; 6] = [32_768.0, 31_250.0, 32_768.0, 32_768.0, 1.0, 1.0];

impl Health {
  /// Seconds since its program started, for the first 64.
  pub fn running(&self) -> f64 {
    f64::from(self.times[0]) / RATE[0]
  }

  pub fn ask(role: Role) -> Result<Self> {
    let answer = port::ask(role, 5)?;
    let (Some((stack, rest)), true) =
      (answer.split_at_checked(6), answer.len() == 26)
    else {
      return Err(format!("strange answer {answer:?}").into());
    };
    let number = |b: &[u8]| b.iter().fold(0, |n, b| n << 7 | u32::from(*b));
    Ok(Self {
      stack: [number(&stack[..3]), number(&stack[3..])],
      woken: rest[0] == 1,
      strength: rest[19],
      times: std::array::from_fn(|i| number(&rest[1 + 3 * i..][..3])),
    })
  }
}

/// `seconds`: below 60, or the counters go round.
pub fn power(seconds: u64) -> Result<()> {
  let before = Health::ask(Role::Half)?.times;
  sleep(Duration::from_secs(seconds));
  let after = Health::ask(Role::Half)?.times;
  let [time, on @ .., requests, answers]: [f64; 6] = std::array::from_fn(|i| {
    f64::from(after[i].wrapping_sub(before[i]) & 0x1F_FFFF) / RATE[i]
  });
  let mut sum = 0.0;
  for ((name, on), cost) in ["processor", "sending", "receiving"]
    .iter()
    .zip(on)
    .zip(COST)
  {
    sum += on / time * cost;
    println!(
      "{name:<10} {:6.2} ms per second, {:4.0} uA",
      1000.0 * on / time,
      on / time * cost
    );
  }
  println!(
    "{:.1} messages per second, {:.1} % without an answer",
    requests / time,
    100.0 * (requests - answers).max(0.0) / requests
  );
  println!("together {sum:.0} uA, with USB and without key scanning");
  Ok(())
}
