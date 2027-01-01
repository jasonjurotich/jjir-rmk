//! USB-MIDI 1.0 event packets: 4 bytes, the first says how many of the other
//! three count.

pub type Packet = [u8; 4];

/// Packet of a Note On or Note Off.
pub fn message(bytes: [u8; 3]) -> Packet {
  [bytes[0] >> 4, bytes[0], bytes[1], bytes[2]]
}

/// Packets of a complete SysEx message, F0 to F7.
pub fn sysex(message: &[u8]) -> impl Iterator<Item = Packet> + '_ {
  let last = message.len().div_ceil(3).saturating_sub(1);
  message.chunks(3).enumerate().map(move |(i, part)| {
    let mut packet = [4, 0, 0, 0];
    if i == last {
      packet[0] = 4 + part.len() as u8;
    }
    packet[1..=part.len()].copy_from_slice(part);
    packet
  })
}
