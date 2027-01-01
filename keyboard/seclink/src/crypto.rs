//! The key exchange and the sealed frames. See the crate documentation.

use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce, Tag};
use hkdf::Hkdf;
use ml_kem::kem::{Decapsulate, Encapsulate, KeyExport};
use ml_kem::{DecapsulationKey768, EncapsulationKey768, Seed};
use rand_core::CryptoRng;
use sha2::{Digest, Sha384};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroize;

const EK_LEN: usize = 1184;
const CT_LEN: usize = 1088;
const X_LEN: usize = 32;
const SEED_LEN: usize = 64;
const TAG_LEN: usize = 16;
const COUNTER_LEN: usize = 4;
pub const MSG1_LEN: usize = EK_LEN + X_LEN;
pub const MSG2_LEN: usize = CT_LEN + X_LEN;
pub const KEY_LEN: usize = 32;
/// Half to dongle, then dongle to half.
pub const KEYS_LEN: usize = 2 * KEY_LEN;
/// Bytes that sealing adds.
pub const OVERHEAD: usize = COUNTER_LEN + TAG_LEN;
/// What the dongle keeps between HELLO and REPLY.
pub const SECRET_LEN: usize = SEED_LEN + X_LEN;
pub const BOND_LEN: usize = 32;
pub const ID_LEN: usize = 8;

const SALT: &[u8] = b"corne seclink v2 ML-KEM-768 + X25519 + bond";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
  /// Wrong length.
  Length,
  /// The other side's public key is invalid.
  Key,
  /// Not sealed with this key, or changed on the way.
  Forged,
  /// An old frame again.
  Replay,
  /// Frames before this one were removed on the way.
  Missing,
  /// 2^32 frames were sent with this key: a new session is needed.
  Exhausted,
}

/// The secret one half and the dongle share since their first session.
pub type Bond = [u8; BOND_LEN];

pub fn new_bond(rng: &mut impl CryptoRng) -> Bond {
  let mut bond = [0; BOND_LEN];
  rng.fill_bytes(&mut bond);
  bond
}

/// Sent in clear so each side can tell which secret the other holds. It
/// reveals nothing about it. All zero = none.
pub fn bond_id(bond: Option<&Bond>) -> [u8; ID_LEN] {
  let mut id = [0; ID_LEN];
  if let Some(bond) = bond {
    let hash = Sha384::new()
      .chain_update(b"seclink bond id")
      .chain_update(bond)
      .finalize();
    id.copy_from_slice(&hash[..ID_LEN]);
  }
  id
}

/// Everything that both sides said and that the keys must depend on.
#[derive(Clone, Copy)]
pub struct Transcript<'a> {
  pub dongle_id: &'a [u8; ID_LEN],
  pub half_id: &'a [u8; ID_LEN],
  pub half: u8,
  pub msg1: &'a [u8; MSG1_LEN],
}

fn derive(
  kem: &[u8],
  dh: &[u8],
  bond: Option<&Bond>,
  said: Transcript,
  msg2: &[u8; MSG2_LEN],
  keys: &mut [u8; KEYS_LEN],
) {
  let mut input = [0u8; 2 * KEY_LEN + BOND_LEN];
  input[..KEY_LEN].copy_from_slice(kem);
  input[KEY_LEN..2 * KEY_LEN].copy_from_slice(dh);
  if let Some(bond) = bond {
    input[2 * KEY_LEN..].copy_from_slice(bond);
  }
  let info = Sha384::new()
    .chain_update([said.half])
    .chain_update(said.dongle_id)
    .chain_update(said.half_id)
    .chain_update(said.msg1)
    .chain_update(msg2)
    .finalize();
  // 64 bytes is far below the limit of HKDF-SHA-384, so this cannot fail.
  let _ = Hkdf::<Sha384>::new(Some(SALT), &input).expand(&info, keys);
  input.zeroize();
}

/// Dongle, step 1: new keys for this session.
pub fn dongle_start(
  rng: &mut impl CryptoRng,
  secret: &mut [u8; SECRET_LEN],
  msg1: &mut [u8; MSG1_LEN],
) {
  rng.fill_bytes(secret);
  let decapsulation = decapsulation_key(secret);
  let ours = x25519_secret(&secret[SEED_LEN..]);
  msg1[..EK_LEN].copy_from_slice(&decapsulation.encapsulation_key().to_bytes());
  msg1[EK_LEN..].copy_from_slice(PublicKey::from(&ours).as_bytes());
}

/// Half: answers HELLO and derives the keys.
pub fn half_respond(
  rng: &mut impl CryptoRng,
  bond: Option<&Bond>,
  said: Transcript,
  msg2: &mut [u8; MSG2_LEN],
  keys: &mut [u8; KEYS_LEN],
) -> Result<(), Error> {
  let bytes = ml_kem::array::Array::try_from(&said.msg1[..EK_LEN])
    .map_err(|_| Error::Length)?;
  let theirs = EncapsulationKey768::new(&bytes).map_err(|_| Error::Key)?;
  let (ciphertext, mut kem) = theirs.encapsulate_with_rng(rng);
  let mut random = [0; X_LEN];
  rng.fill_bytes(&mut random);
  let ours = x25519_secret(&random);
  random.zeroize();
  let dh = ours.diffie_hellman(&x25519_public(&said.msg1[EK_LEN..]));
  if !dh.was_contributory() {
    kem.zeroize();
    return Err(Error::Key);
  }
  msg2[..CT_LEN].copy_from_slice(&ciphertext);
  msg2[CT_LEN..].copy_from_slice(PublicKey::from(&ours).as_bytes());
  derive(&kem, dh.as_bytes(), bond, said, msg2, keys);
  kem.zeroize();
  Ok(())
}

/// Dongle, step 2: reads REPLY, derives the keys and wipes `secret`.
pub fn dongle_finish(
  secret: &mut [u8; SECRET_LEN],
  bond: Option<&Bond>,
  said: Transcript,
  msg2: &[u8; MSG2_LEN],
  keys: &mut [u8; KEYS_LEN],
) -> Result<(), Error> {
  if secret.iter().all(|b| *b == 0) {
    return Err(Error::Key);
  }
  let decapsulation = decapsulation_key(secret);
  let ours = x25519_secret(&secret[SEED_LEN..]);
  secret.zeroize();
  let ciphertext = ml_kem::array::Array::try_from(&msg2[..CT_LEN])
    .map_err(|_| Error::Length)?;
  let mut kem = decapsulation.decapsulate(&ciphertext);
  let dh = ours.diffie_hellman(&x25519_public(&msg2[CT_LEN..]));
  if !dh.was_contributory() {
    kem.zeroize();
    return Err(Error::Key);
  }
  derive(&kem, dh.as_bytes(), bond, said, msg2, keys);
  kem.zeroize();
  Ok(())
}

fn decapsulation_key(secret: &[u8; SECRET_LEN]) -> DecapsulationKey768 {
  let mut seed = Seed::default();
  seed.copy_from_slice(&secret[..SEED_LEN]);
  let key = DecapsulationKey768::from_seed(seed);
  seed.zeroize();
  key
}

fn x25519_secret(bytes: &[u8]) -> StaticSecret {
  let mut copy = [0; X_LEN];
  copy.copy_from_slice(bytes);
  let secret = StaticSecret::from(copy);
  copy.zeroize();
  secret
}

fn x25519_public(bytes: &[u8]) -> PublicKey {
  let mut copy = [0; X_LEN];
  copy.copy_from_slice(bytes);
  PublicKey::from(copy)
}

fn nonce(counter: u32) -> Nonce {
  let mut nonce = [0u8; 12];
  nonce[..4].copy_from_slice(&counter.to_le_bytes());
  Nonce::from(nonce)
}

/// Seals frames for one direction of one session.
///
/// ChaCha20-Poly1305 has 256-bit keys like AES-256-GCM, for which the chip has
/// no hardware: with that one in software, each key press came 1.8 ms later.
pub struct Sealer {
  key: [u8; KEY_LEN],
  next: u32,
}

impl Sealer {
  pub fn new(key: &[u8; KEY_LEN]) -> Self {
    Self { key: *key, next: 0 }
  }

  /// Writes counter, ciphertext and tag to `frame`, which must be exactly
  /// `plain.len() + OVERHEAD` long. `kind` cannot be changed on the way.
  pub fn seal(
    &mut self,
    kind: u8,
    plain: &[u8],
    frame: &mut [u8],
  ) -> Result<(), Error> {
    if frame.len() != plain.len() + OVERHEAD {
      return Err(Error::Length);
    }
    let counter = self.next;
    self.next = counter.checked_add(1).ok_or(Error::Exhausted)?;
    let (head, rest) = frame.split_at_mut(COUNTER_LEN);
    let (body, tag) = rest.split_at_mut(plain.len());
    head.copy_from_slice(&counter.to_le_bytes());
    body.copy_from_slice(plain);
    let made = ChaCha20Poly1305::new((&self.key).into())
      .encrypt_inout_detached(&nonce(counter), &[kind], body.into())
      .map_err(|_| Error::Length)?;
    tag.copy_from_slice(&made);
    Ok(())
  }
}

impl Drop for Sealer {
  fn drop(&mut self) {
    self.key.zeroize();
  }
}

/// Opens frames of one direction of one session.
pub struct Opener {
  key: [u8; KEY_LEN],
  next: u32,
}

impl Opener {
  pub fn new(key: &[u8; KEY_LEN]) -> Self {
    Self { key: *key, next: 0 }
  }

  /// Decrypts `frame` where it is and returns the plain bytes.
  pub fn open<'a>(
    &mut self,
    kind: u8,
    frame: &'a mut [u8],
  ) -> Result<&'a [u8], Error> {
    let plain_len = frame.len().checked_sub(OVERHEAD).ok_or(Error::Length)?;
    let (head, rest) = frame.split_at_mut(COUNTER_LEN);
    let (body, tag) = rest.split_at_mut(plain_len);
    let counter = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    if counter < self.next {
      return Err(Error::Replay);
    }
    // The radio link delivers everything in order, so a gap is an attack: a
    // removed key release would leave the key pressed.
    if counter > self.next {
      return Err(Error::Missing);
    }
    let after = counter.checked_add(1).ok_or(Error::Exhausted)?;
    let tag = Tag::try_from(&*tag).map_err(|_| Error::Length)?;
    if ChaCha20Poly1305::new((&self.key).into())
      .decrypt_inout_detached(
        &nonce(counter),
        &[kind],
        (&mut *body).into(),
        &tag,
      )
      .is_err()
    {
      body.zeroize();
      return Err(Error::Forged);
    }
    self.next = after;
    Ok(body)
  }
}

impl Drop for Opener {
  fn drop(&mut self) {
    self.key.zeroize();
  }
}
