//! Reads what a compiled program puts into flash.

use crate::Result;

#[derive(Debug)]
pub struct Program {
  /// Address and bytes.
  pub flash: Vec<(u32, Vec<u8>)>,
  /// Bytes of variables.
  pub ram: u32,
}

pub fn read(file: &[u8]) -> Result<Program> {
  let word = |at: usize| -> Result<u32> {
    let bytes = file.get(at..).and_then(|f| f.first_chunk());
    Ok(u32::from_le_bytes(
      *bytes.ok_or("the program file is cut short")?,
    ))
  };
  let half =
    |at: usize| Ok::<_, Box<dyn std::error::Error>>(word(at)? & 0xFFFF);
  // 32 bits, little-endian, for ARM.
  if file.get(..6) != Some(b"\x7FELF\x01\x01") || half(0x12)? != 40 {
    return Err("not a program for the board".into());
  }
  let table = word(0x1C)? as usize;
  let (size, count) = (half(0x2A)? as usize, half(0x2C)? as usize);
  let mut program = Program {
    flash: vec![],
    ram: 0,
  };
  for entry in (0..count).map(|n| table + n * size) {
    const LOAD: u32 = 1;
    if word(entry)? != LOAD {
      continue;
    }
    let offset = word(entry + 4)? as usize;
    let (virt, phys) = (word(entry + 8)?, word(entry + 12)?);
    let (in_file, in_memory) = (word(entry + 16)? as usize, word(entry + 20)?);
    if virt >= 0x2000_0000 {
      program.ram += in_memory;
    }
    if in_file > 0 {
      let data = file.get(offset..offset + in_file);
      let data = data.ok_or("the program file is cut short")?;
      program.flash.push((phys, data.to_vec()));
    }
  }
  Ok(program)
}
