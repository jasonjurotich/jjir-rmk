//! Tells the XIAO of the keyboard every 2 s that it is in this Mac, so that
//! the left middle thumb is Ctrl+Cmd+Tab, not a pointer grid (`keys::place`). Runs all the time:
//! `corne-here.plist`. `corne-here ask`: what the thumb opens now.

use std::time::{Duration, Instant};

use midir::{Ignore, MidiInput, MidiOutput, MidiOutputConnection};
use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};

const MAC: [u8; 6] = [0xF0, 0x7D, 0x5A, 0x34, 1, 0xF7];
const ASK: [u8; 6] = [0xF0, 0x7D, 0x5A, 0x34, 0, 0xF7];
const EVERY_S: f64 = 2.0;

/// The XIAO, also the spare one; not the spare half.
fn is_xiao(name: &str) -> bool {
  name.contains("Corne") && !name.contains("half")
}

/// Every one that is in the Mac now.
fn connect() -> Vec<MidiOutputConnection> {
  let new = || MidiOutput::new("corne-here").ok();
  let Some(all) = new() else {
    return vec![];
  };
  let ports = all.ports();
  let mine = ports
    .iter()
    .filter(|p| all.port_name(p).is_ok_and(|name| is_xiao(&name)));
  mine
    .filter_map(|port| new()?.connect(port, "corne-here").ok())
    .collect()
}

/// Prints the answers: 0 Ctrl+Cmd+Tab, 1 to 4 the grid of an iPhone, the same
/// sideways, an iPad, the same sideways, 5 any computer.
fn ask() {
  let new = || {
    let mut input = MidiInput::new("corne-here").ok()?;
    input.ignore(Ignore::None);
    Some(input)
  };
  let ports = new().map(|input| input.ports()).unwrap_or_default();
  let ears = ports.iter().filter_map(|port| {
    let input = new()?;
    let name = input.port_name(port).ok()?;
    let hear = |_, bytes: &[u8], name: &mut String| {
      if let [0xF0, 0x7D, 0x5A, 0x35, n, 0xF7] = *bytes {
        println!("{name}: {n}");
      }
    };
    let ear = input.connect(port, "corne-here", hear, name.clone());
    is_xiao(&name).then_some(ear.ok()?)
  });
  let ears: Vec<_> = ears.collect();
  let mut mouths = connect();
  mouths.iter_mut().for_each(|c| {
    let _ = c.send(&ASK);
  });
  std::thread::sleep(Duration::from_millis(500));
  drop(ears);
}

fn main() {
  if std::env::args().nth(1).as_deref() == Some("ask") {
    return ask();
  }
  let mut known = 0;
  loop {
    let mut all = connect();
    let told = all.iter_mut().filter_map(|c| c.send(&MAC).ok()).count();
    if told != known {
      println!("XIAOs that know it: {told}");
      known = told;
    }
    // The system hears of new devices only here; and it still has to send.
    // SAFETY: a constant of the system.
    let mode = unsafe { kCFRunLoopDefaultMode };
    let start = Instant::now();
    CFRunLoop::run_in_mode(mode, EVERY_S, false);
    // Without anything to wait for it returns at once.
    let rest = EVERY_S - start.elapsed().as_secs_f64();
    if rest > 0.0 {
      std::thread::sleep(Duration::from_secs_f64(rest));
    }
    drop(all);
  }
}
