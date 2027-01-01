use std::vec::Vec;

use super::*;

const NET: u32 = 0x1122_3344;

/// Small deterministic generator: every failure can be replayed by its seed.
struct Rng(u64);
impl Rng {
  fn next(&mut self) -> u32 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    (self.0 >> 16) as u32
  }
  fn percent(&mut self, p: u32) -> bool {
    self.next() % 100 < p
  }
}

/// One half and the dongle on a bad radio channel.
struct Air {
  rng: Rng,
  loss: u32,
  half: Half,
  dongle: DonglePeer,
  to_dongle: Vec<u8>,
  to_half: Vec<u8>,
  resets_half: usize,
  resets_dongle: usize,
  failures: u32,
}

impl Air {
  fn new(seed: u64, loss: u32) -> Self {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let half = Half::new(NET, 1, rng.next());
    Self {
      rng,
      loss,
      half,
      dongle: DonglePeer::new(NET, 1),
      to_dongle: Vec::new(),
      to_half: Vec::new(),
      resets_half: 0,
      resets_dongle: 0,
      failures: 0,
    }
  }

  fn exchange(&mut self) {
    let mut a = [0; MAX_FRAME];
    let n = self.half.request().encode(&mut a);
    // A frame can arrive twice; a full stream above can refuse it.
    let copies = if self.rng.percent(self.loss) {
      0
    } else {
      1 + self.rng.percent(10) as usize
    };
    let mut answered = false;
    for _ in 0..copies {
      let room = if self.rng.percent(10) { 0 } else { MAX_PAYLOAD };
      let req = Frame::decode(&a[..n]).unwrap();
      match self.dongle.on_request(&req, room) {
        Event::Reset => {
          self.resets_dongle += 1;
          self.to_dongle.clear();
        }
        Event::Data(d) => self.to_dongle.extend_from_slice(d),
        Event::None => {}
      }
      let mut b = [0; MAX_FRAME];
      let m = self.dongle.reply(&req).encode(&mut b);
      if self.rng.percent(self.loss) {
        continue;
      }
      let room = if self.rng.percent(10) { 0 } else { MAX_PAYLOAD };
      let epoch = self.rng.next();
      answered = true;
      match self
        .half
        .on_reply(&Frame::decode(&b[..m]).unwrap(), room, epoch)
      {
        Event::Reset => {
          self.resets_half += 1;
          self.to_half.clear();
        }
        Event::Data(d) => self.to_half.extend_from_slice(d),
        Event::None => {}
      }
    }
    self.failures = if answered { 0 } else { self.failures + 1 };
    if self.failures == 25 {
      let epoch = self.rng.next();
      if self.half.is_up() {
        self.half.give_up(epoch);
        self.resets_half += 1;
        self.to_half.clear();
      }
    }
  }

  fn open(&mut self) {
    for _ in 0..500 {
      if self.half.is_up() {
        return;
      }
      self.exchange();
    }
    panic!("never connected");
  }
}

fn bytes(rng: &mut Rng, len: usize) -> Vec<u8> {
  (0..len).map(|_| rng.next() as u8).collect()
}

#[test]
fn both_directions_arrive_complete_and_in_order_on_a_bad_channel() {
  for seed in 1..=300 {
    for loss in [0, 10, 30] {
      let mut air = Air::new(seed, loss);
      air.open();
      let up = bytes(&mut Rng(seed + 7), 1500);
      let down = bytes(&mut Rng(seed + 9), 1500);
      let (mut u, mut d, mut rounds) = (0, 0, 0);
      while air.to_dongle.len() < up.len() || air.to_half.len() < down.len() {
        u += air.half.load(&up[u..]);
        d += air.dongle.load(&down[d..]);
        air.exchange();
        rounds += 1;
        assert!(rounds < 5000, "stuck: seed {seed} loss {loss}");
      }
      assert_eq!(air.to_dongle, up, "seed {seed} loss {loss}");
      assert_eq!(air.to_half, down, "seed {seed} loss {loss}");
      assert_eq!(
        (air.resets_half, air.resets_dongle),
        (1, 1),
        "seed {seed} loss {loss}"
      );
    }
  }
}

#[test]
fn a_replugged_dongle_gets_a_new_session_with_an_empty_stream() {
  for seed in 1..=300 {
    let mut air = Air::new(seed, 10);
    air.open();
    assert!(air.half.load(b"half a mess") > 0);
    air.dongle = DonglePeer::new(NET, 1);
    air.to_dongle.clear();
    let before = air.half.epoch_for_test();
    while air.half.epoch_for_test() == before {
      air.exchange();
    }
    air.open();
    let mut sent = 0;
    while air.to_dongle.len() < 5 {
      sent += air.half.load(&b"fresh"[sent..]);
      air.exchange();
    }
    assert_eq!(air.to_dongle, b"fresh", "seed {seed}");
  }
}

#[test]
fn a_restarted_half_replaces_its_old_session() {
  let mut air = Air::new(5, 0);
  air.open();
  air.half.load(b"old");
  air.exchange();
  air.half = Half::new(NET, 1, 99);
  air.open();
  assert_eq!(air.resets_dongle, 2);
  while air.to_dongle.is_empty() {
    air.half.load(b"new");
    air.exchange();
  }
  assert_eq!(air.to_dongle, b"new");
}

#[test]
fn a_silent_dongle_closes_the_session() {
  let mut air = Air::new(6, 0);
  air.open();
  air.loss = 100;
  for _ in 0..100 {
    air.exchange();
  }
  assert!(!air.half.is_up());
  assert_eq!(air.resets_half, 2);
}

#[test]
fn a_late_copy_of_open_does_not_reset_a_session_in_use() {
  let mut air = Air::new(7, 0);
  let mut open = [0; MAX_FRAME];
  let n = air.half.request().encode(&mut open);
  air.open();
  while air.to_dongle.is_empty() {
    air.half.load(b"abc");
    air.exchange();
  }
  let late = Frame::decode(&open[..n]).unwrap();
  assert_eq!(air.dongle.on_request(&late, MAX_PAYLOAD), Event::None);
  assert_eq!(air.dongle.reply(&late).kind, Kind::Data);
}

#[test]
fn other_keyboards_and_the_other_half_are_ignored() {
  let mut dongle = DonglePeer::new(NET, 1);
  for (net, id) in [(NET + 1, 1), (NET, 0)] {
    let other = Half::new(net, id, 1);
    assert_eq!(
      dongle.on_request(&other.request(), MAX_PAYLOAD),
      Event::None
    );
    assert!(!dongle.is_up());
  }
}

#[test]
fn random_bytes_never_panic() {
  let mut rng = Rng(42);
  let mut dongle = DonglePeer::new(NET, 1);
  let mut half = Half::new(NET, 1, 1);
  for _ in 0..200_000 {
    let mut b = [0u8; MAX_FRAME];
    let len = rng.next() as usize % (MAX_FRAME + 1);
    b.iter_mut().for_each(|x| *x = rng.next() as u8);
    if rng.percent(80) {
      b[..2].copy_from_slice(&[0x4A, 0x52]);
      b[2..6].copy_from_slice(&NET.to_le_bytes());
      b[6] = if rng.percent(50) { 0x81 } else { 1 };
      b[7] = 1 + (rng.next() % 3) as u8;
      b[8..12].copy_from_slice(&1u32.to_le_bytes());
    }
    if let Some(f) = Frame::decode(&b[..len]) {
      dongle.on_request(&f, MAX_PAYLOAD);
      dongle.reply(&f);
      half.on_reply(&f, MAX_PAYLOAD, 1);
    }
  }
}
