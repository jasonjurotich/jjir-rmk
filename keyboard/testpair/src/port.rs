//! The MIDI ports of the test boards.

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput};

use crate::Result;
use crate::boards::Role;

/// "Corne TEST MIDI" is not part of "Corne TEST half MIDI".
fn is(name: &str, role: Role) -> bool {
  name.contains(role.port())
}

pub fn send(role: Role, kind: u8) -> Result<()> {
  let output = MidiOutput::new("testpair")?;
  let ports = output.ports();
  let mut mine = ports
    .iter()
    .filter(|p| output.port_name(p).is_ok_and(|n| is(&n, role)));
  let port = mine.next().ok_or("no MIDI port")?;
  let mut connection = output.connect(port, "testpair")?;
  connection.send(&[0xF0, 0x7D, 0x5A, kind, 0xF7])?;
  // The system sends it in the background.
  std::thread::sleep(Duration::from_millis(100));
  Ok(())
}

pub struct Ear {
  /// Microseconds of the Mac's clock, and the message.
  pub heard: Receiver<(u64, Vec<u8>)>,
  _connection: MidiInputConnection<()>,
}

pub fn listen(role: Role) -> Result<Ear> {
  let mut input = MidiInput::new("testpair")?;
  input.ignore(Ignore::None);
  let ports = input.ports();
  let mut mine = ports
    .iter()
    .filter(|p| input.port_name(p).is_ok_and(|n| is(&n, role)));
  let port = mine.next().ok_or("no MIDI port")?.clone();
  let (tell, heard) = mpsc::channel();
  let hear = move |at, bytes: &[u8], _: &mut ()| {
    let _ = tell.send((at, bytes.to_vec()));
  };
  let connection = input.connect(&port, "testpair", hear, ())?;
  Ok(Ear {
    heard,
    _connection: connection,
  })
}

/// Asks a question; the answer without its frame.
pub fn ask(role: Role, kind: u8) -> Result<Vec<u8>> {
  let ear = listen(role)?;
  send(role, kind)?;
  while let Ok((_, m)) = ear.heard.recv_timeout(Duration::from_secs(2)) {
    if let [0xF0, 0x7D, 0x5A, k, rest @ .., 0xF7] = &m[..]
      && *k == kind + 1
    {
      return Ok(rest.to_vec());
    }
  }
  Err("no answer".into())
}
