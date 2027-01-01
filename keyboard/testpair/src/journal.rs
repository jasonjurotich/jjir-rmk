//! What the test XIAO wrote down about its connections
//! (`midi/src/journal.rs`).

use crate::Result;
use crate::boards::Role;
use crate::port;

const PAGES: u8 = 8;
const PER_PAGE: usize = 3;
const PER_ENTRY: usize = 14;
const NEVER: u32 = 0x1F_FFFF;

fn number(bytes: &[u8]) -> u32 {
  bytes.iter().fold(0, |n, b| n << 7 | u32::from(*b))
}

/// The newest first.
pub fn show() -> Result<()> {
  for page in 0..PAGES {
    let answer = port::ask(Role::Xiao, 0x20 + 2 * page)?;
    if answer.len() < 4 {
      return Err(format!("strange answer {answer:?}").into());
    }
    let now = number(&answer[..3]);
    let (entries, _) = answer[4..].as_chunks::<PER_ENTRY>();
    for e in entries {
      let ms = |at: usize| match number(&e[at..at + 3]) {
        NEVER => "-".to_string(),
        ms => format!("{ms} ms"),
      };
      println!(
        "{} s ago: half {}, silent {}, ready after {}, first key {}, -{} dBm",
        now.saturating_sub(number(&e[1..4])),
        e[0],
        ms(4),
        ms(7),
        ms(10),
        e[13]
      );
    }
    if entries.len() < PER_PAGE {
      break;
    }
  }
  Ok(())
}
