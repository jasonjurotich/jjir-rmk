//! A two-way byte stream between two tasks that comes up and goes down.
//!
//! Used twice: radio task <-> session, and session <-> RMK. Every connection
//! has its own number, so a task that has not noticed the end of the old one
//! can never put its bytes into the new one.

use core::cell::RefCell;
use core::future::poll_fn;
use core::task::Poll;

use critical_section::Mutex;
use embassy_sync::waitqueue::WakerRegistration;
use embassy_time::Instant;
use embedded_io_async::{ErrorKind, ErrorType, Read, Write};
use heapless::Deque;

pub const CAPACITY: usize = 512;

/// The connection this belonged to is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Down;

struct Direction {
  bytes: Deque<u8, CAPACITY>,
  reader: WakerRegistration,
  writer: WakerRegistration,
}

impl Direction {
  const fn new() -> Self {
    Self {
      bytes: Deque::new(),
      reader: WakerRegistration::new(),
      writer: WakerRegistration::new(),
    }
  }

  fn room(&self) -> usize {
    CAPACITY - self.bytes.len()
  }

  /// All or nothing.
  fn put(&mut self, data: &[u8]) -> bool {
    if data.len() > self.room() {
      return false;
    }
    for byte in data {
      let _ = self.bytes.push_back(*byte);
    }
    self.reader.wake();
    true
  }

  fn take(&mut self, buf: &mut [u8]) -> usize {
    let n = buf.len().min(self.bytes.len());
    for slot in &mut buf[..n] {
      *slot = self.bytes.pop_front().unwrap_or(0);
    }
    if n > 0 {
      self.writer.wake();
    }
    n
  }
}

struct Inner {
  number: u32,
  up: bool,
  restart: bool,
  poked: bool,
  proven: Option<Instant>,
  /// One number the dongle has for the half: told on every connection.
  tell: Option<u8>,
  tell_now: bool,
  told: u8,
  /// From the lower side (the radio) to the upper one.
  upward: Direction,
  downward: Direction,
  changed: WakerRegistration,
  poke: WakerRegistration,
}

impl Inner {
  fn change(&mut self, up: bool) {
    self.number = self.number.wrapping_add(1);
    self.up = up;
    self.restart = false;
    self.proven = None;
    self.tell_now = up && self.tell.is_some();
    for direction in [&mut self.upward, &mut self.downward] {
      direction.bytes.clear();
      direction.reader.wake();
      direction.writer.wake();
    }
    self.changed.wake();
  }
}

pub struct Wire(Mutex<RefCell<Inner>>);

impl Default for Wire {
  fn default() -> Self {
    Self::new()
  }
}

impl Wire {
  pub const fn new() -> Self {
    Self(Mutex::new(RefCell::new(Inner {
      number: 0,
      up: false,
      restart: false,
      poked: false,
      proven: None,
      tell: None,
      tell_now: false,
      told: 0,
      upward: Direction::new(),
      downward: Direction::new(),
      changed: WakerRegistration::new(),
      poke: WakerRegistration::new(),
    })))
  }

  fn with<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
    critical_section::with(|cs| f(&mut self.0.borrow_ref_mut(cs)))
  }

  // ---- the lower side, which owns the connection ----

  /// A new connection starts, empty.
  pub fn bring_up(&self) {
    self.with(|w| w.change(true));
  }

  pub fn bring_down(&self) {
    self.with(|w| {
      if w.up {
        w.change(false);
      }
    });
  }

  /// Space for bytes going up.
  pub fn room(&self) -> usize {
    self.with(|w| w.upward.room())
  }

  /// Hands bytes up, all or nothing.
  pub fn deliver(&self, data: &[u8]) -> bool {
    self.with(|w| w.up && w.upward.put(data))
  }

  /// Bytes the upper side wants to send; 0 when there are none.
  pub fn collect(&self, buf: &mut [u8]) -> usize {
    self.with(|w| w.downward.take(buf))
  }

  /// Waits until `collect` or `to_tell` has something, or a restart is wanted.
  pub async fn wait_outgoing(&self) {
    poll_fn(|cx| {
      self.with(|w| {
        if !w.downward.bytes.is_empty() || w.restart || w.tell_now {
          return Poll::Ready(());
        }
        w.downward.reader.register(cx.waker());
        Poll::Pending
      })
    })
    .await
  }

  /// The number for the other side, once per connection and change.
  pub fn to_tell(&self) -> Option<u8> {
    self.with(|w| core::mem::take(&mut w.tell_now).then_some(w.tell)?)
  }

  /// The other side told its number.
  pub fn hear(&self, number: u8) {
    self.with(|w| w.told = number);
  }

  /// What the other side told last, or 0.
  pub fn told(&self) -> u8 {
    self.with(|w| w.told)
  }

  /// Waits until the upper side had something to send but no connection.
  pub async fn wait_poke(&self) {
    poll_fn(|cx| {
      self.with(|w| {
        if core::mem::take(&mut w.poked) {
          return Poll::Ready(());
        }
        w.poke.register(cx.waker());
        Poll::Pending
      })
    })
    .await
  }

  /// The upper side gave up on this connection and wants a new one.
  pub fn restart_wanted(&self) -> bool {
    self.with(|w| w.restart)
  }

  /// When the partner last sent something authentic in this connection.
  pub fn proven(&self) -> Option<Instant> {
    self.with(|w| w.proven)
  }

  // ---- the upper side ----

  /// Dongle: a number for the half, now and on every later connection.
  pub fn tell(&self, number: u8) {
    self.with(|w| {
      w.tell = Some(number);
      w.tell_now = w.up;
      w.downward.reader.wake();
    });
  }

  /// Waits for a connection other than `after`.
  pub async fn next_connection(&self, after: Option<u32>) -> Connection<'_> {
    poll_fn(|cx| {
      self.with(|w| {
        if w.up && after != Some(w.number) {
          let number = w.number;
          return Poll::Ready(Connection { wire: self, number });
        }
        w.changed.register(cx.waker());
        Poll::Pending
      })
    })
    .await
  }

  pub fn is_up(&self) -> bool {
    self.with(|w| w.up)
  }

  /// The number of the connection; 0 without one.
  pub fn number(&self) -> u32 {
    self.with(|w| if w.up { w.number } else { 0 })
  }
}

/// The upper side of one connection.
#[derive(Clone, Copy)]
pub struct Connection<'a> {
  wire: &'a Wire,
  number: u32,
}

impl Connection<'_> {
  pub fn number(&self) -> u32 {
    self.number
  }

  /// Waits for at least one byte.
  pub async fn read(&self, buf: &mut [u8]) -> Result<usize, Down> {
    poll_fn(|cx| {
      self.wire.with(|w| {
        if !w.up || w.number != self.number {
          return Poll::Ready(Err(Down));
        }
        let n = w.upward.take(buf);
        if n > 0 || buf.is_empty() {
          return Poll::Ready(Ok(n));
        }
        w.upward.reader.register(cx.waker());
        Poll::Pending
      })
    })
    .await
  }

  /// Waits for the end of this connection.
  pub async fn closed(&self) {
    poll_fn(|cx| {
      self.wire.with(|w| {
        if !w.up || w.number != self.number {
          return Poll::Ready(());
        }
        w.changed.register(cx.waker());
        Poll::Pending
      })
    })
    .await
  }

  pub async fn read_exact(&self, buf: &mut [u8]) -> Result<(), Down> {
    let mut done = 0;
    while done < buf.len() {
      done += self.read(&mut buf[done..]).await?;
    }
    Ok(())
  }

  /// Sends up to `CAPACITY` bytes as one piece that is never cut in half.
  pub async fn send(&self, data: &[u8]) -> Result<(), Down> {
    poll_fn(|cx| {
      self.wire.with(|w| {
        if !w.up || w.number != self.number {
          return Poll::Ready(Err(Down));
        }
        if w.downward.put(data) {
          return Poll::Ready(Ok(()));
        }
        w.downward.writer.register(cx.waker());
        Poll::Pending
      })
    })
    .await
  }

  pub async fn send_all(&self, data: &[u8]) -> Result<(), Down> {
    for piece in data.chunks(CAPACITY / 2) {
      self.send(piece).await?;
    }
    Ok(())
  }

  /// Tells the lower side that the partner just proved who it is.
  pub fn prove(&self) {
    self.wire.with(|w| {
      if w.up && w.number == self.number {
        w.proven = Some(Instant::now());
      }
    });
  }

  /// Asks the lower side to end this connection and open a new one.
  pub fn restart(&self) {
    self.wire.with(|w| {
      if w.up && w.number == self.number {
        w.restart = true;
        w.downward.reader.wake();
      }
    });
  }
}

/// What RMK's split code reads and writes on the dongle: ONE connection. After
/// its end reading waits for ever, because RMK would repeat a failed read at
/// once and without end; stop it with `Connection::closed`.
pub struct DonglePort<'a>(pub Connection<'a>);

/// The same on a half, which always runs: without a connection, reading waits
/// and what is written is dropped, so no old key press arrives later.
pub struct HalfPort<'a> {
  wire: &'a Wire,
  connection: Option<Connection<'a>>,
}

impl<'a> HalfPort<'a> {
  pub fn new(wire: &'a Wire) -> Self {
    Self {
      wire,
      connection: None,
    }
  }
}

impl embedded_io_async::Error for Down {
  fn kind(&self) -> ErrorKind {
    ErrorKind::NotConnected
  }
}

impl core::fmt::Display for Down {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("not connected")
  }
}

impl core::error::Error for Down {}

impl ErrorType for DonglePort<'_> {
  type Error = Down;
}

impl Read for DonglePort<'_> {
  async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Down> {
    match self.0.read(buf).await {
      Ok(n) => Ok(n),
      Err(Down) => core::future::pending().await,
    }
  }
}

impl Write for DonglePort<'_> {
  async fn write(&mut self, buf: &[u8]) -> Result<usize, Down> {
    self.0.send(buf).await.map(|()| buf.len())
  }

  async fn flush(&mut self) -> Result<(), Down> {
    Ok(())
  }
}

impl ErrorType for HalfPort<'_> {
  type Error = Down;
}

impl Read for HalfPort<'_> {
  async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Down> {
    loop {
      let connection = match self.connection {
        Some(connection) => connection,
        None => {
          let new = self.wire.next_connection(None).await;
          self.connection = Some(new);
          // Ends a message that the old connection left half-read in RMK.
          buf[0] = 0;
          return Ok(1);
        }
      };
      match connection.read(buf).await {
        Ok(n) => return Ok(n),
        Err(Down) => self.connection = None,
      }
    }
  }
}

impl Write for HalfPort<'_> {
  async fn write(&mut self, buf: &[u8]) -> Result<usize, Down> {
    let number = self.wire.with(|w| {
      if !w.up {
        w.poked = true;
        w.poke.wake();
      }
      w.up.then_some(w.number)
    });
    if let Some(number) = number {
      let _ = Connection {
        wire: self.wire,
        number,
      }
      .send(buf)
      .await;
    }
    Ok(buf.len())
  }

  async fn flush(&mut self) -> Result<(), Down> {
    Ok(())
  }
}
