//! The UF2 format: 512-byte blocks that each carry 256 bytes and their
//! address. <https://github.com/microsoft/uf2>

use std::collections::BTreeMap;

use crate::Result;

const START_0: u32 = 0x0A32_4655;
const START_1: u32 = 0x9E5D_5157;
const END: u32 = 0x0AB1_6F30;
const HAS_FAMILY: u32 = 0x2000;
/// The nRF52840 in the Adafruit bootloader.
const FAMILY: u32 = 0xADA5_2840;
const PAGE: u32 = 256;

pub type Pages = BTreeMap<u32, [u8; PAGE as usize]>;

/// The parts of a program as whole pages; gaps are erased flash.
pub fn pages(parts: &[(u32, Vec<u8>)]) -> Pages {
  let mut pages = Pages::new();
  for (at, data) in parts {
    for (at, byte) in (*at..).zip(data) {
      let page = pages.entry(at - at % PAGE).or_insert([0xFF; 256]);
      page[(at % PAGE) as usize] = *byte;
    }
  }
  pages
}

pub fn write(parts: &[(u32, Vec<u8>)]) -> Vec<u8> {
  let pages = pages(parts);
  let count = pages.len() as u32;
  let mut out = Vec::with_capacity(pages.len() * 512);
  for (n, (at, data)) in (0..).zip(&pages) {
    let start = out.len();
    for word in [START_0, START_1, HAS_FAMILY, *at, PAGE, n, count, FAMILY] {
      out.extend(word.to_le_bytes());
    }
    out.extend(data);
    out.resize(start + 508, 0);
    out.extend(END.to_le_bytes());
  }
  out
}

/// What the bootloader will make of a file.
pub fn read(file: &[u8]) -> Result<Pages> {
  let (blocks, []) = file.as_chunks::<512>() else {
    return Err("not whole blocks".into());
  };
  let mut pages = Pages::new();
  for (n, block) in (0..).zip(blocks) {
    let word = |i: usize| {
      let b = &block[4 * i..4 * i + 4];
      u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    };
    let head = [word(0), word(1), word(2), word(4), word(5), word(6)];
    let want = [START_0, START_1, HAS_FAMILY, PAGE, n, blocks.len() as u32];
    if head != want || word(7) != FAMILY || word(127) != END {
      return Err(format!("block {n} is wrong").into());
    }
    let mut data = [0; 256];
    data.copy_from_slice(&block[32..288]);
    pages.insert(word(3), data);
  }
  Ok(pages)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parts_that_share_a_page_stay_together() {
    let parts = vec![(0x26000, vec![1; 300]), (0x26000 + 310, vec![2; 1000])];
    let file = write(&parts);
    let pages = read(&file).unwrap();
    assert_eq!(pages.len(), 6);
    let byte = |at: u32| pages[&(at - at % 256)][(at % 256) as usize];
    assert_eq!(byte(0x26000 + 299), 1);
    assert_eq!(byte(0x26000 + 300), 0xFF);
    assert_eq!(byte(0x26000 + 310), 2);
    assert_eq!(byte(0x26000 + 1309), 2);
    assert!(read(&file[..700]).is_err());
  }
}
