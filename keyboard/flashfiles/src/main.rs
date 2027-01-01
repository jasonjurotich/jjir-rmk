//! `cargo run` here builds every firmware and writes the `.uf2` files to
//! `flash/`, which git ignores: the file of the dongle contains your own macros.

use std::path::Path;
use std::process::Command;
use std::{env, fs};

use flashfiles::{Result, elf, uf2};

const HALF: u32 = 0x26000;
const XIAO: u32 = 0x27000;
/// The pair secrets begin here (corne/build.rs).
const END: u32 = 0xEA000;
const RAM: std::ops::Range<u32> = 0x2000_0008..0x2004_0000;

struct File {
  program: &'static str,
  start: u32,
  name: &'static str,
}

const fn file(program: &'static str, start: u32, name: &'static str) -> File {
  File {
    program,
    start,
    name,
  }
}

const KEYBOARD: [File; 5] = [
  file("left", HALF, "left"),
  file("right", HALF, "right"),
  file("dongle", XIAO, "dongle"),
  file("unpair-half", HALF, "unpair-half"),
  file("unpair-dongle", XIAO, "unpair-dongle"),
];
const TEST_PAIR: [File; 2] = [
  file("player", HALF, "test-half-that-plays"),
  file("dongle", XIAO, "test-dongle"),
];

fn main() -> Result<()> {
  let here = Path::new(env!("CARGO_MANIFEST_DIR"));
  let (corne, out) = (here.join("../corne"), here.join("../flash"));
  fs::create_dir_all(&out)?;
  make(&corne, &out, &["--bins"], &KEYBOARD)?;
  let test = [
    "--features",
    "test-pair",
    "--bin",
    "player",
    "--bin",
    "dongle",
  ];
  make(&corne, &out, &test, &TEST_PAIR)?;
  println!("Files are in {}", out.canonicalize()?.display());
  Ok(())
}

fn make(corne: &Path, out: &Path, args: &[&str], files: &[File]) -> Result<()> {
  let cargo = env::var_os("CARGO").unwrap_or("cargo".into());
  let status = Command::new(cargo)
    .args(["build", "--release", "--quiet"])
    .args(args)
    .current_dir(corne)
    // Ours are for the Mac.
    .env_remove("RUSTFLAGS")
    .env_remove("CARGO_ENCODED_RUSTFLAGS")
    .status()?;
  if !status.success() {
    return Err("the firmware does not build".into());
  }
  for file in files {
    let program = corne
      .join("target/thumbv7em-none-eabihf/release")
      .join(file.program);
    let program = elf::read(&fs::read(program)?)?;
    check(&program, file.start).map_err(|e| format!("{}: {e}", file.name))?;
    let bytes = uf2::write(&program.flash);
    if uf2::read(&bytes)? != uf2::pages(&program.flash) {
      return Err(format!("{}: the file does not read back", file.name).into());
    }
    let path = out.join(file.name).with_extension("uf2");
    fs::write(&path, bytes)?;
    let size: usize = program.flash.iter().map(|(_, d)| d.len()).sum();
    println!(
      "{:<22} {:>4} KB program, {:>3} KB variables",
      file.name,
      size.div_ceil(1024),
      program.ram.div_ceil(1024),
    );
  }
  Ok(())
}

/// Refuses a program that would damage the board or could not start.
fn check(program: &elf::Program, start: u32) -> Result<()> {
  for (at, data) in &program.flash {
    let end = at + data.len() as u32;
    if *at < start || end > END {
      return Err(format!("{at:#x}..{end:#x} is outside its space").into());
    }
  }
  let Some((_, first)) = program.flash.iter().find(|(at, _)| *at == start)
  else {
    return Err("nothing at its start address".into());
  };
  let word = |n: usize| -> Option<u32> {
    Some(u32::from_le_bytes(*first.get(4 * n..)?.first_chunk()?))
  };
  let (Some(stack), Some(reset)) = (word(0), word(1)) else {
    return Err("no start table".into());
  };
  if !RAM.contains(&stack) || !stack.is_multiple_of(8) {
    return Err(format!("stack at {stack:#x}").into());
  }
  // Bit 0 of a code address is set on this processor.
  if reset & 1 == 0 || !(start..END).contains(&reset) {
    return Err(format!("starts at {reset:#x}").into());
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  fn program(at: u32, stack: u32, reset: u32) -> elf::Program {
    let mut data = stack.to_le_bytes().to_vec();
    data.extend(reset.to_le_bytes());
    elf::Program {
      flash: vec![(at, data)],
      ram: 0,
    }
  }

  #[test]
  fn refuses_dangerous_programs() {
    let good = program(HALF, 0x2002_0008, HALF + 0x101);
    assert!(check(&good, HALF).is_ok());
    assert!(check(&good, XIAO).is_err(), "half's file for the XIAO");
    for (at, stack, reset) in [
      (0, 0x2002_0008, HALF + 1),
      (END - 4, 0x2002_0008, HALF + 1),
      (HALF, 0x1000, HALF + 1),
      (HALF, 0x2002_0008, HALF + 0x100),
      (HALF, 0x2002_0008, 0xF4001),
    ] {
      assert!(check(&program(at, stack, reset), HALF).is_err());
    }
  }
}
