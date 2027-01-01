//! Who says what, and when: from a fresh connection to a keyed one.
//!
//! Both sides run forever. Whatever goes wrong (a forged frame, an unknown
//! partner, a silent one) ends the connection and starts a new one; nothing is
//! ever sent without encryption instead.

use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use zeroize::Zeroize;

use crate::crypto::*;
pub use crate::job::Job;
use crate::job::JobKind;
use crate::wire::{Connection, Down, Wire};

const HELLO: u8 = 1;
const REPLY: u8 = 2;
const CONFIRM: u8 = 3;
const BOND: u8 = 4;
const BOND_ACK: u8 = 5;
const APP: u8 = 6;
/// Dongle: one byte beside RMK's messages (`Wire::tell`).
const TELL: u8 = 7;

const CONFIRM_TEXT: &[u8] = b"seclink ok";
const HEADER: usize = 3;
/// Plain bytes in one frame: a whole RMK message.
const CHUNK: usize = 64;
const FRAME: usize = CHUNK + OVERHEAD;

/// Longer than two handshakes, one waiting for the other.
const STEP: Duration = Duration::from_secs(5);
/// Pause after a failed attempt. On the dongle it stays short, or a stranger
/// who fails on purpose would lock out the real half; the half has a battery.
const PAUSE_DONGLE: Duration = Duration::from_secs(1);
const PAUSE_HALF: Duration = Duration::from_secs(16);
/// The half also waits while the dongle pauses after failures.
const HELLO_WAIT: Duration = Duration::from_secs(1 + 5);
/// The half sends something sealed at least this often. Only that proves that
/// it is there: everything outside the sealed frames can be forged.
const ALIVE: Duration = Duration::from_millis(1000);
/// Less for the second half: with the same rhythm, two halves that once sent at
/// the same moment would go on doing so, and lose the message every time.
const ALIVE_LESS: Duration = Duration::from_millis(30);
/// Without it for this long the dongle ends the session, and RMK releases the
/// keys of that half.
const GONE: Duration = Duration::from_millis(4000);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorageError;

/// What the firmware provides.
#[allow(async_fn_in_trait)]
pub trait Platform {
  /// Runs `job.compute` without blocking the caller's executor.
  async fn compute(&mut self, job: &'static mut Job) -> &'static mut Job;
  /// The stored pair secret. `Err` if the flash cannot be read: that must
  /// never look like "not paired yet", which trusts whoever comes first.
  fn bonds(&mut self) -> Result<Bonds, StorageError>;
  /// Must be on flash when this returns true.
  fn save(&mut self, bonds: &Bonds) -> bool;
}

/// `sure`: the other side is known to have it, so nothing else is accepted.
/// `offered` (dongle only): sent, but the answer did not arrive.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Bonds {
  pub sure: Option<Bond>,
  pub offered: Option<Bond>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
  /// The radio link ended.
  Down,
  /// No answer in time.
  Silent,
  /// The other side has another pair secret, or none.
  Stranger,
  /// A message that makes no sense or is not authentic.
  Invalid,
  /// The flash did not take the pair secret.
  Storage,
}

impl From<Down> for End {
  fn from(_: Down) -> Self {
    End::Down
  }
}

impl From<Error> for End {
  fn from(_: Error) -> Self {
    End::Invalid
  }
}

/// Reads one message of exactly `N` bytes that must be a `kind`.
async fn receive<const N: usize>(
  from: Connection<'_>,
  kind: u8,
  body: &mut [u8; N],
) -> Result<(), End> {
  let mut header = [0; HEADER];
  from.read_exact(&mut header).await?;
  let len = usize::from(u16::from_le_bytes([header[1], header[2]]));
  if header[0] != kind || len != N {
    return Err(End::Invalid);
  }
  Ok(from.read_exact(body).await?)
}

fn header(kind: u8, len: usize) -> [u8; HEADER] {
  let len = (len as u16).to_le_bytes();
  [kind, len[0], len[1]]
}

async fn send_sealed(
  to: Connection<'_>,
  sealer: &mut Sealer,
  kind: u8,
  plain: &[u8],
) -> Result<(), End> {
  let mut out = [0; HEADER + FRAME];
  let end = HEADER + plain.len() + OVERHEAD;
  out[..HEADER].copy_from_slice(&header(kind, plain.len() + OVERHEAD));
  sealer.seal(kind, plain, &mut out[HEADER..end])?;
  Ok(to.send(&out[..end]).await?)
}

async fn within<T>(
  limit: Duration,
  step: impl Future<Output = Result<T, End>>,
) -> Result<T, End> {
  with_timeout(limit, step).await.unwrap_or(Err(End::Silent))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
  Half,
  Dongle,
}

/// Carries RMK's bytes until the connection ends.
async fn carry(
  radio: Connection<'_>,
  app: &Wire,
  mut sealer: Sealer,
  mut opener: Opener,
  side: Side,
  alive: Duration,
) -> End {
  app.bring_up();
  let incoming = async {
    let mut head = [0; HEADER];
    let mut body = [0; FRAME];
    loop {
      let frame = async {
        radio.read_exact(&mut head).await?;
        let len = usize::from(u16::from_le_bytes([head[1], head[2]]));
        let known = head[0] == APP || (head[0] == TELL && side == Side::Half);
        if !known || len > FRAME {
          return Err(End::Invalid);
        }
        radio.read_exact(&mut body[..len]).await?;
        Ok(len)
      };
      let len = match side {
        Side::Dongle => within(GONE, frame).await?,
        Side::Half => frame.await?,
      };
      let plain = opener.open(head[0], &mut body[..len])?;
      radio.prove();
      if head[0] == TELL {
        let [number] = plain else {
          return Err(End::Invalid);
        };
        app.hear(*number);
        continue;
      }
      // RMK reads all the time, so a full stream means it is stuck.
      if !app.deliver(plain) {
        return Err::<(), End>(End::Invalid);
      }
    }
  };
  let outgoing = async {
    let mut plain = [0; CHUNK];
    loop {
      if side == Side::Half {
        select(app.wait_outgoing(), Timer::after(alive)).await;
      } else {
        app.wait_outgoing().await;
      }
      if let Some(number) = app.to_tell() {
        send_sealed(radio, &mut sealer, TELL, &[number]).await?;
      }
      let n = app.collect(&mut plain);
      if n > 0 || side == Side::Half {
        send_sealed(radio, &mut sealer, APP, &plain[..n]).await?;
      }
      plain[..n].zeroize();
    }
    #[allow(unreachable_code)]
    Ok::<(), End>(())
  };
  let end = match select(incoming, outgoing).await {
    Either::First(r) | Either::Second(r) => r.err().unwrap_or(End::Invalid),
  };
  app.bring_down();
  end
}

/// When a session was keyed, for the diagnostics.
pub trait Observer {
  fn keyed(&self) {}
  fn ended(&self, _why: End) {}
}

impl Observer for () {}

/// The dongle's side for one half. `pairing_until`: last moment to accept a
/// half that has no secret yet.
pub async fn run_dongle(
  half: u8,
  radio: &Wire,
  app: &Wire,
  platform: &mut impl Platform,
  mut job: &'static mut Job,
  pairing_until: Instant,
  observer: &impl Observer,
) -> ! {
  let mut last = None;
  let mut failures = 0u32;
  loop {
    let connection = radio.next_connection(last).await;
    last = Some(connection.number());
    job.half = half;
    let result;
    (job, result) =
      dongle_handshake(connection, platform, job, pairing_until).await;
    job.wipe();
    let end = match result {
      Ok((sealer, opener)) => {
        failures = 0;
        observer.keyed();
        carry(connection, app, sealer, opener, Side::Dongle, ALIVE).await
      }
      Err(end) => end,
    };
    observer.ended(end);
    if end != End::Down {
      Timer::after(pause(failures).min(PAUSE_DONGLE)).await;
      failures += 1;
      connection.restart();
    }
  }
}

fn pause(failures: u32) -> Duration {
  Duration::from_millis(250) * (1 << failures.min(6))
}

type Keyed = Result<(Sealer, Opener), End>;

async fn dongle_handshake(
  radio: Connection<'_>,
  platform: &mut impl Platform,
  mut job: &'static mut Job,
  pairing_until: Instant,
) -> (&'static mut Job, Keyed) {
  let Ok(mut bonds) = platform.bonds() else {
    return (job, Err(End::Storage));
  };
  job.dongle_id = bond_id(bonds.sure.as_ref().or(bonds.offered.as_ref()));
  job.kind = JobKind::DongleStart;
  job = platform.compute(job).await;

  let asked = within(STEP, async {
    radio.send(&header(HELLO, MSG1_LEN + ID_LEN)).await?;
    radio.send_all(&job.msg1).await?;
    radio.send(&job.dongle_id).await?;
    let mut head = [0; HEADER];
    radio.read_exact(&mut head).await?;
    if head != header(REPLY, MSG2_LEN + ID_LEN) {
      return Err(End::Invalid);
    }
    radio.read_exact(&mut job.msg2).await?;
    Ok(radio.read_exact(&mut job.half_id).await?)
  })
  .await;
  if let Err(end) = asked {
    return (job, Err(end));
  }

  // Only a pair that never finished pairing may start without a secret.
  let none = [0; ID_LEN];
  let known = if let Some(sure) = bonds.sure {
    (job.half_id == bond_id(Some(&sure))).then_some(Some(sure))
  } else if job.half_id == none {
    (Instant::now() <= pairing_until).then_some(None)
  } else {
    bonds
      .offered
      .filter(|b| job.half_id == bond_id(Some(b)))
      .map(Some)
  };
  let Some(bond) = known else {
    return (job, Err(End::Stranger));
  };

  job.bond = bond;
  job.kind = JobKind::DongleFinish;
  job = platform.compute(job).await;
  if job.failed {
    return (job, Err(End::Invalid));
  }
  let (from_half, to_half) = job.keys();
  let mut sealer = Sealer::new(&to_half);
  let mut opener = Opener::new(&from_half);

  let finished = within(STEP, async {
    send_sealed(radio, &mut sealer, CONFIRM, CONFIRM_TEXT).await?;
    let shared = match bond {
      Some(bond) => bond,
      None => {
        // Kept as "offered" until the half says it has it: whichever message
        // is lost, the next session finds a secret both sides know.
        let new = job.fresh;
        bonds.offered = Some(new);
        if !platform.save(&bonds) {
          return Err(End::Storage);
        }
        send_sealed(radio, &mut sealer, BOND, &new).await?;
        new
      }
    };
    // The half's first sealed message proves that it has the same keys.
    let mut ack = [0; ID_LEN + OVERHEAD];
    receive(radio, BOND_ACK, &mut ack).await?;
    if opener.open(BOND_ACK, &mut ack)? != bond_id(Some(&shared)) {
      return Err(End::Invalid);
    }
    radio.prove();
    if bonds.sure != Some(shared) {
      bonds = Bonds {
        sure: Some(shared),
        offered: None,
      };
      if !platform.save(&bonds) {
        return Err(End::Storage);
      }
    }
    Ok(())
  })
  .await;
  (job, finished.map(|()| (sealer, opener)))
}

/// The half's side. It also pairs only until `pairing_until`; after that a
/// half without a secret must be switched off and on.
pub async fn run_half(
  half: u8,
  radio: &Wire,
  app: &Wire,
  platform: &mut impl Platform,
  mut job: &'static mut Job,
  pairing_until: Instant,
  observer: &impl Observer,
) -> ! {
  let mut last = None;
  let mut failures = 0u32;
  loop {
    let connection = radio.next_connection(last).await;
    last = Some(connection.number());
    job.half = half;
    let result;
    (job, result) =
      half_handshake(connection, platform, job, pairing_until).await;
    job.wipe();
    let end = match result {
      Ok((sealer, opener)) => {
        failures = 0;
        observer.keyed();
        let alive = ALIVE - ALIVE_LESS * u32::from(half);
        carry(connection, app, sealer, opener, Side::Half, alive).await
      }
      Err(end) => end,
    };
    observer.ended(end);
    if end != End::Down {
      Timer::after(pause(failures).min(PAUSE_HALF)).await;
      failures += 1;
      connection.restart();
    }
  }
}

async fn half_handshake(
  radio: Connection<'_>,
  platform: &mut impl Platform,
  mut job: &'static mut Job,
  pairing_until: Instant,
) -> (&'static mut Job, Keyed) {
  let Ok(Bonds { sure: bond, .. }) = platform.bonds() else {
    return (job, Err(End::Storage));
  };
  if bond.is_none() && Instant::now() > pairing_until {
    return (job, Err(End::Stranger));
  }
  job.half_id = bond_id(bond.as_ref());
  let heard = within(HELLO_WAIT, async {
    let mut head = [0; HEADER];
    radio.read_exact(&mut head).await?;
    if head != header(HELLO, MSG1_LEN + ID_LEN) {
      return Err(End::Invalid);
    }
    radio.read_exact(&mut job.msg1).await?;
    Ok(radio.read_exact(&mut job.dongle_id).await?)
  })
  .await;
  if let Err(end) = heard {
    return (job, Err(end));
  }
  if bond.is_some() && job.dongle_id != job.half_id {
    return (job, Err(End::Stranger));
  }

  job.bond = bond;
  job.kind = JobKind::HalfRespond;
  job = platform.compute(job).await;
  if job.failed {
    return (job, Err(End::Invalid));
  }
  let (to_dongle, from_dongle) = job.keys();
  let mut sealer = Sealer::new(&to_dongle);
  let mut opener = Opener::new(&from_dongle);
  let confirmed = within(STEP, async {
    radio.send(&header(REPLY, MSG2_LEN + ID_LEN)).await?;
    radio.send_all(&job.msg2).await?;
    radio.send(&job.half_id).await?;
    let mut confirm = [0; CONFIRM_TEXT.len() + OVERHEAD];
    receive(radio, CONFIRM, &mut confirm).await?;
    if opener.open(CONFIRM, &mut confirm)? != CONFIRM_TEXT {
      return Err(End::Invalid);
    }
    let mut id = job.half_id;
    if bond.is_none() {
      let mut frame = [0; BOND_LEN + OVERHEAD];
      receive(radio, BOND, &mut frame).await?;
      let mut new = [0; BOND_LEN];
      new.copy_from_slice(opener.open(BOND, &mut frame)?);
      frame.zeroize();
      if !platform.save(&Bonds {
        sure: Some(new),
        offered: None,
      }) {
        return Err(End::Storage);
      }
      id = bond_id(Some(&new));
      new.zeroize();
    }
    send_sealed(radio, &mut sealer, BOND_ACK, &id).await
  })
  .await;
  (job, confirmed.map(|()| (sealer, opener)))
}
