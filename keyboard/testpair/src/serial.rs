//! New firmware through the serial port of the bootloader. Unlike its drive,
//! this needs no folder, so it works while the Mac is locked too, but not
//! surely: locked or not, about one time in four the bootloader stops
//! answering halfway, and then only its drive helps. Prefer the drive.
//!
//! The protocol is Nordic's old DFU, as in Adafruit's bootloader: packets in
//! SLIP frames, and an answer to each.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::thread::sleep;
use std::time::{Duration, Instant};

use rustix::termios::{
  OptionalActions, QueueSelector, SpecialCodeIndex, tcflush, tcgetattr,
  tcsetattr,
};

use crate::Result;

const START: u32 = 3;
const INIT: u32 = 1;
const DATA: u32 = 4;
const STOP: u32 = 5;
const PIECE: usize = 512;
const PAGE: usize = 4096;

/// The program inside a `.uf2` file, without holes.
pub fn program(uf2: &[u8]) -> Result<Vec<u8>> {
  let word = |b: &[u8], at: usize| {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
  };
  let mut all: Vec<u8> = vec![];
  let mut first = None;
  for block in uf2.as_chunks::<512>().0 {
    let (at, size) = (word(block, 12), word(block, 16).min(476));
    let at = at.checked_sub(*first.get_or_insert(at));
    let at = at.filter(|at| *at >= all.len() && *at < 0xD_0000);
    all.resize(at.ok_or("the pieces of the file are not in order")?, 0xFF);
    all.extend(&block[32..32 + size]);
  }
  if all.is_empty() {
    return Err("no program in the file".into());
  }
  all.resize(all.len().next_multiple_of(4), 0xFF);
  Ok(all)
}

fn crc16(bytes: &[u8]) -> u16 {
  bytes.iter().fold(0xFFFF, |crc: u16, byte| {
    let mut crc = crc.swap_bytes() ^ u16::from(*byte);
    crc ^= (crc & 0xFF) >> 4;
    crc ^= crc << 12;
    crc ^ (crc & 0xFF) << 5
  })
}

fn frame(number: u8, content: &[u8]) -> Vec<u8> {
  // 1100: with a checksum, wants an answer. 14: the kind of packet.
  let len = content.len();
  let mut packet = vec![
    number | ((number + 1) % 8) << 3 | 0xC0,
    14 | ((len & 0x0F) << 4) as u8,
    (len >> 4) as u8,
  ];
  let sum = packet.iter().fold(0_u8, |sum, b| sum.wrapping_add(*b));
  packet.push(sum.wrapping_neg());
  packet.extend(content);
  packet.extend(crc16(&packet).to_le_bytes());
  let mut out = vec![0xC0];
  for byte in packet {
    match byte {
      0xC0 => out.extend([0xDB, 0xDC]),
      0xDB => out.extend([0xDB, 0xDD]),
      _ => out.push(byte),
    }
  }
  out.push(0xC0);
  out
}

struct Line {
  port: File,
  number: u8,
}

impl Line {
  fn open(path: &str) -> Result<Self> {
    let port = OpenOptions::new().read(true).write(true).open(path)?;
    let mut settings = tcgetattr(&port)?;
    settings.make_raw();
    // A read waits at most 0.1 s.
    settings.special_codes[SpecialCodeIndex::VMIN] = 0;
    settings.special_codes[SpecialCodeIndex::VTIME] = 1;
    tcsetattr(&port, OptionalActions::Flush, &settings)?;
    sleep(Duration::from_millis(100));
    Ok(Self { port, number: 0 })
  }

  /// Sends a packet until the board confirms it.
  fn send(&mut self, kind: u32, content: &[u8]) -> Result<()> {
    self.number = (self.number + 1) % 8;
    let packet = [&kind.to_le_bytes(), content].concat();
    let mut heard = None;
    for _ in 0..4 {
      self.port.write_all(&frame(self.number, &packet))?;
      heard = self.answer()?;
      match heard {
        Some(next) if next == (self.number + 1) % 8 => return Ok(()),
        // Left over from an earlier try: count on from there.
        Some(next) if kind == START => self.number = next,
        _ => {}
      }
    }
    Err(format!(
      "packet {kind}, number {}: heard {heard:?}",
      self.number
    ))?
  }

  /// The number of the packet that the board wants next.
  fn answer(&mut self) -> Result<Option<u8>> {
    let end = Instant::now() + Duration::from_secs(2);
    let mut heard: Vec<u8> = vec![];
    while Instant::now() < end {
      let mut some = [0; 64];
      let count = self.port.read(&mut some)?;
      heard.extend(&some[..count]);
      let whole = heard.iter().rposition(|b| *b == 0xC0).unwrap_or(0);
      let mut frames = heard[..whole].split(|b| *b == 0xC0);
      if let Some(last) = frames.rfind(|f| f.len() >= 4) {
        return Ok(Some(last[0] >> 3 & 7));
      }
    }
    Ok(None)
  }
}

impl Drop for Line {
  /// Closing waits for what the board has not taken, maybe forever.
  fn drop(&mut self) {
    let _ = tcflush(&self.port, QueueSelector::IOFlush);
  }
}

/// Afterwards the board checks the program and starts it.
pub fn write(path: &str, program: &[u8]) -> Result<()> {
  let mut line = Line::open(path)?;
  let size = u32::try_from(program.len())?.to_le_bytes();
  // An application (4); no radio library, no bootloader.
  let start = [4_u32.to_le_bytes(), [0; 4], [0; 4], size].concat();
  line.send(START, &start)?;
  // Now it erases, up to 90 ms per page.
  let pages = program.len() / PAGE + 1;
  sleep(Duration::from_millis(90 * pages as u64));
  // Kind of board, chip, any version, one radio library allowed: any.
  let mut init = vec![];
  for half in [0x0052, 52840, 0xFFFF, 0xFFFF, 1, 0xFFFE, crc16(program), 0] {
    init.extend(half.to_le_bytes());
  }
  line.send(INIT, &init)?;
  for (i, piece) in program.chunks(PIECE).enumerate() {
    line.send(DATA, piece)?;
    if i % (PAGE / PIECE) == 0 {
      sleep(Duration::from_millis(100));
    }
  }
  sleep(Duration::from_millis(100));
  line.send(STOP, &[])
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn checksum() {
    // The known value of this CRC (CCITT, starting with FFFF).
    assert_eq!(crc16(b"123456789"), 0x29B1);
  }

  #[test]
  fn frames() {
    let frame = frame(1, &[5, 0, 0xC0, 0xDB]);
    assert_eq!(frame[..5], [0xC0, 0xD1, 0x4E, 0, 0xE1]);
    assert_eq!(frame[5..11], [5, 0, 0xDB, 0xDC, 0xDB, 0xDD]);
    assert_eq!(frame.last(), Some(&0xC0));
  }

  #[test]
  fn program_with_a_hole() {
    let block = |at: u32, byte: u8| {
      let mut block = [0; 512];
      block[12..16].copy_from_slice(&at.to_le_bytes());
      block[16..20].copy_from_slice(&256_u32.to_le_bytes());
      block[32..288].fill(byte);
      block
    };
    let file = [block(0x26000, 1), block(0x26200, 2)].concat();
    let all = program(&file).unwrap();
    assert_eq!(all.len(), 768);
    assert_eq!([all[0], all[256], all[512]], [1, 0xFF, 2]);
    let turned = [block(0x26200, 1), block(0x26000, 2)].concat();
    assert!(program(&turned).is_err());
    assert!(program(&[]).is_err());
  }
}
