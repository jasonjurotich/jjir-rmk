//! Post-quantum encryption of everything between a half and the dongle.
//!
//! Ported from `pqlink` (repo zmk-pq-split), which runs on the keyboard since
//! 2026-12-04, with the same algorithms and the same rules for the pair
//! secret. New here: no C interface, no `unsafe`, and the message order is
//! code in `session` instead of Bluetooth characteristics.
//!
//! ```text
//! dongle -> half  HELLO   = ML-KEM-768 key || X25519 key || id of its secret
//! half -> dongle  REPLY   = ML-KEM-768 ciphertext || X25519 key || id
//! both            keys    = HKDF-SHA-384(ML-KEM || X25519 || pair secret,
//!                                        info = SHA-384(ids || HELLO || REPLY))
//! dongle -> half  CONFIRM = sealed; the half sends no key before it
//! first time      BOND    = the new pair secret, sealed
//! half -> dongle  ACK     = sealed: the half has the same keys
//! then            APP     = sealed, both ways
//! ```
//!
//! The pair secret is what proves WHO is on the other end. The very first
//! pairing has none yet, so it trusts whoever answers: the dongle allows it
//! only for a few minutes after it is plugged in, the half only for a few
//! minutes after it is switched on.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod crypto;
mod job;
pub mod session;
pub mod store;
pub mod wire;
