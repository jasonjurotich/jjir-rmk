//! The computing part of a key exchange.

use rand_core::CryptoRng;
use zeroize::Zeroize;

use crate::crypto::*;

/// Space for one key exchange. It travels to the task that computes it, so
/// that the radio and the keys never wait for the 0.2 s it takes.
pub struct Job {
  pub(crate) kind: JobKind,
  pub(crate) half: u8,
  pub(crate) failed: bool,
  pub(crate) bond: Option<Bond>,
  pub(crate) dongle_id: [u8; ID_LEN],
  pub(crate) half_id: [u8; ID_LEN],
  pub(crate) secret: [u8; SECRET_LEN],
  pub(crate) msg1: [u8; MSG1_LEN],
  pub(crate) msg2: [u8; MSG2_LEN],
  pub(crate) keys: [u8; KEYS_LEN],
  /// A new pair secret, made together with the first keys of a new pair.
  pub(crate) fresh: Bond,
}

#[derive(Clone, Copy)]
pub(crate) enum JobKind {
  DongleStart,
  DongleFinish,
  HalfRespond,
}

impl Default for Job {
  fn default() -> Self {
    Self::new()
  }
}

impl Job {
  pub const fn new() -> Self {
    Self {
      kind: JobKind::DongleStart,
      half: 0,
      failed: false,
      bond: None,
      dongle_id: [0; ID_LEN],
      half_id: [0; ID_LEN],
      secret: [0; SECRET_LEN],
      msg1: [0; MSG1_LEN],
      msg2: [0; MSG2_LEN],
      keys: [0; KEYS_LEN],
      fresh: [0; BOND_LEN],
    }
  }

  /// The slow part. Run it where it blocks nobody.
  pub fn compute(&mut self, rng: &mut impl CryptoRng) {
    let said = Transcript {
      dongle_id: &self.dongle_id,
      half_id: &self.half_id,
      half: self.half,
      msg1: &self.msg1,
    };
    let bond = self.bond.as_ref();
    self.failed = match self.kind {
      JobKind::DongleStart => {
        dongle_start(rng, &mut self.secret, &mut self.msg1);
        false
      }
      JobKind::DongleFinish => {
        if bond.is_none() {
          self.fresh = new_bond(rng);
        }
        dongle_finish(&mut self.secret, bond, said, &self.msg2, &mut self.keys)
          .is_err()
      }
      JobKind::HalfRespond => {
        half_respond(rng, bond, said, &mut self.msg2, &mut self.keys).is_err()
      }
    };
  }

  pub(crate) fn wipe(&mut self) {
    self.secret.zeroize();
    self.keys.zeroize();
    self.fresh.zeroize();
    if let Some(bond) = &mut self.bond {
      bond.zeroize();
    }
    self.bond = None;
  }

  /// Splits the keys into (half to dongle, dongle to half).
  pub(crate) fn keys(&self) -> ([u8; KEY_LEN], [u8; KEY_LEN]) {
    let (mut a, mut b) = ([0; KEY_LEN], [0; KEY_LEN]);
    a.copy_from_slice(&self.keys[..KEY_LEN]);
    b.copy_from_slice(&self.keys[KEY_LEN..]);
    (a, b)
  }
}
