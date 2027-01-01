//! Compiled programs and `.uf2` files.

pub mod elf;
pub mod uf2;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
