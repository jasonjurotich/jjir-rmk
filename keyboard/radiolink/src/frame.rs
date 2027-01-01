//! Bytes on the air. The radio adds the length byte and the CRC.

/// 802.15.4 allows 127 bytes including its 2-byte CRC.
pub const MAX_FRAME: usize = 125;
pub const HEADER_LEN: usize = 14;
pub const MAX_PAYLOAD: usize = MAX_FRAME - HEADER_LEN;

const MAGIC: [u8; 2] = [0x4A, 0x52];
/// Set in frames sent by the dongle, so a half never answers another half.
const FROM_DONGLE: u8 = 0x80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
  /// Half: start session `epoch`. Dongle: session `epoch` started.
  Open = 1,
  Data = 2,
  /// Dongle: I do not know this session, open a new one.
  Unknown = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame<'a> {
  /// Which keyboard this is, so two keyboards in one room do not mix.
  pub net: u32,
  pub half: u8,
  pub from_dongle: bool,
  pub kind: Kind,
  pub epoch: u32,
  pub seq: u8,
  pub ack: u8,
  pub payload: &'a [u8],
}

impl<'a> Frame<'a> {
  /// Writes the frame and returns its length.
  pub fn encode(&self, out: &mut [u8; MAX_FRAME]) -> usize {
    out[..2].copy_from_slice(&MAGIC);
    out[2..6].copy_from_slice(&self.net.to_le_bytes());
    out[6] = self.half | if self.from_dongle { FROM_DONGLE } else { 0 };
    out[7] = self.kind as u8;
    out[8..12].copy_from_slice(&self.epoch.to_le_bytes());
    out[12] = self.seq;
    out[13] = self.ack;
    let end = HEADER_LEN + self.payload.len();
    out[HEADER_LEN..end].copy_from_slice(self.payload);
    end
  }

  /// None for anything that is not one of our frames.
  pub fn decode(bytes: &'a [u8]) -> Option<Self> {
    if bytes.len() < HEADER_LEN
      || bytes.len() > MAX_FRAME
      || bytes[..2] != MAGIC
    {
      return None;
    }
    let kind = match bytes[7] {
      1 => Kind::Open,
      2 => Kind::Data,
      3 => Kind::Unknown,
      _ => return None,
    };
    Some(Self {
      net: u32::from_le_bytes(bytes[2..6].try_into().ok()?),
      half: bytes[6] & !FROM_DONGLE,
      from_dongle: bytes[6] & FROM_DONGLE != 0,
      kind,
      epoch: u32::from_le_bytes(bytes[8..12].try_into().ok()?),
      seq: bytes[12],
      ack: bytes[13],
      payload: &bytes[HEADER_LEN..],
    })
  }
}
