//! Memory map per board. The Adafruit bootloader stays at the end of the flash
//! and starts the firmware after the space it reserves at the beginning:
//! 0x26000 on the halves (nice!nano), 0x27000 on the XIAO.
use std::path::PathBuf;
use std::{env, fs};

const HALF: u32 = 0x26000;
const XIAO: u32 = 0x27000;
/// The pair secrets are here (src/lib.rs), and from 0xEC000 on the settings of
/// ZMK, so that going back to it needs no new pairing.
const END: u32 = 0xEA000;
/// The first 8 bytes of RAM belong to the bootloader's MBR.
const RAM: u32 = 0x2000_0008;
const RAM_LEN: u32 = 256 * 1024 - 8;
/// The stack is BELOW the variables: too much of it runs out of the RAM and
/// restarts the board, instead of silently overwriting them.
const STACK: u32 = 128 * 1024;

fn main() {
  let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
  for (bin, start) in [
    ("left", HALF),
    ("right", HALF),
    ("player", HALF),
    ("unpair-half", HALF),
    ("dongle", XIAO),
    ("unpair-dongle", XIAO),
  ] {
    let dir = out.join(bin);
    fs::create_dir_all(&dir).expect("folder for memory.x");
    let map = format!(
      "MEMORY {{\n  FLASH : ORIGIN = {start:#x}, LENGTH = {:#x}\n  \
       RAM : ORIGIN = {:#x}, LENGTH = {:#x}\n}}\n\
       _stack_start = {:#x};\n_stack_end = {RAM:#x};\n",
      END - start,
      RAM + STACK,
      RAM_LEN - STACK,
      RAM + STACK,
    );
    fs::write(dir.join("memory.x"), map).expect("write memory.x");
    // `player` only exists with its feature.
    if bin != "player" || env::var_os("CARGO_FEATURE_TEST_PAIR").is_some() {
      println!("cargo:rustc-link-arg-bin={bin}=-L{}", dir.display());
    }
  }
  println!("cargo:rerun-if-changed=build.rs");
}
