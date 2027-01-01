//! `testpair list`           what is plugged in
//! `testpair add`            write down a spare board whose drive is showing
//! `testpair flash [board]`  new firmware for `xiao`, `half` or both
//! `testpair serial board`   the same without its drive, for a locked Mac
//! `testpair drive board`    it shows its drive and waits
//! `testpair unpair board`   it forgets its partner and gets its firmware again
//! `testpair check [s]`      listen to the notes, then ask battery and stack
//! `testpair nap`            the half turns itself off and wakes at once
//! `testpair picture`        the XIAO takes a picture of an area of this screen:
//!                           it moves the mouse and presses Cmd+Shift+4
//! `testpair wake`           how long the half needs to wake up
//! `testpair freeze board`   it stands still; how long until it restarts
//! `testpair power`          how long the half's processor and radio are on
//! `testpair strength n`     of the half's radio (`dbm` in corne/src/radio.rs)
//! `testpair wait`           until both boards are there
//!
//! Only boards written down in `boards.txt` are ever flashed, and never one whose
//! serial number is in `never.txt`: put the boards of your keyboard there.

mod boards;
mod health;
mod journal;
mod notes;
mod port;
mod serial;
mod usb;
mod wake;

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use boards::Role;
use health::{Health, power};
use usb::Device;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let args: Vec<&str> = args.iter().map(String::as_str).collect();
  match args[..] {
    ["list"] => list(),
    ["add"] => add(),
    ["flash"] => Role::ALL.into_iter().try_for_each(flash),
    ["flash", word] => flash(role(word)?),
    ["serial", word] => through_serial(role(word)?),
    ["drive", word] => open(role(word)?).map(|_| ()),
    ["unpair", word] => unpair(role(word)?),
    ["check"] => check(20),
    ["check", seconds] => check(seconds.parse()?),
    ["power"] => power(20),
    ["strength", n] => {
      let n: u8 = n.parse()?;
      port::send(Role::Xiao, 16 + n.min(15))?;
      sleep(Duration::from_secs(3));
      println!("half: strength {}", Health::ask(Role::Half)?.strength);
      Ok(())
    }
    ["freeze", word] => freeze(role(word)?),
    ["picture"] => port::send(Role::Xiao, 11),
    ["nap"] => port::send(Role::Half, 9),
    ["wake"] => wake::times(5),
    ["journal"] => journal::show(),
    ["wait"] => Role::ALL.into_iter().try_for_each(|role| {
      let serial = boards::serial(role).ok_or("a board is not added yet")?;
      runs(role, &serial, 60)
    }),
    _ => Err(
      "list, add, flash [xiao|half], serial xiao|half, unpair xiao|half, drive xiao|half, freeze xiao|half, check [seconds], power, strength n, picture, nap, wake, journal or wait"
        .into(),
    ),
  }
}

fn list() -> Result<()> {
  for device in usb::devices()? {
    let known = Role::ALL
      .into_iter()
      .find(|r| boards::serial(*r).as_ref() == Some(&device.serial));
    let what = match known {
      _ if boards::is_daily(&device.serial) => "daily keyboard, never touched",
      Some(Role::Xiao) => "test XIAO",
      Some(Role::Half) => "test half",
      None => "",
    };
    let drive = if device.disk.is_some() { "drive" } else { "" };
    println!(
      "{:<18} {:<26} {drive:<6} {what}",
      device.serial, device.name
    );
  }
  Ok(())
}

/// The drive and what its bootloader says about the board.
fn drive(device: &Device) -> Result<Option<(String, String)>> {
  let Some(disk) = &device.disk else {
    return Ok(None);
  };
  let Some(folder) = usb::folder(disk)? else {
    return Ok(None);
  };
  let info = fs::read_to_string(Path::new(&folder).join("INFO_UF2.TXT")).ok();
  Ok(info.map(|info| (folder, info)))
}

fn add() -> Result<()> {
  let mut added = 0;
  for device in usb::devices()? {
    if boards::is_daily(&device.serial) {
      continue;
    }
    let Some((_, info)) = drive(&device)? else {
      continue;
    };
    let role = Role::of_drive(&info).ok_or("unknown kind of board")?;
    boards::write_down(role, &device.serial)?;
    println!("{} is the test {}", device.serial, role.word());
    added += 1;
  }
  if added == 0 {
    return Err("no spare board shows its drive".into());
  }
  Ok(())
}

fn find(serial: &str) -> Result<Option<Device>> {
  Ok(usb::devices()?.into_iter().find(|d| d.serial == serial))
}

/// Tries until it works or the time is over.
fn wait<T>(
  seconds: u64,
  mut look: impl FnMut() -> Result<Option<T>>,
) -> Result<Option<T>> {
  let end = Instant::now() + Duration::from_secs(seconds);
  loop {
    let found = look()?;
    if found.is_some() || Instant::now() > end {
      return Ok(found);
    }
    sleep(Duration::from_millis(300));
  }
}

fn role(word: &str) -> Result<Role> {
  let role = Role::ALL.into_iter().find(|r| r.word() == word);
  Ok(role.ok_or("which board: xiao or half?")?)
}

/// The board erases its secret and shows its drive again.
fn unpair(role: Role) -> Result<()> {
  let (serial, folder) = open(role)?;
  let _ = copy(&folder, &fs::read(role.unpair_file())?);
  // Its drive goes away while the program runs.
  let gone = wait(10, || {
    let device = find(&serial)?;
    Ok(device.is_none_or(|d| d.disk.is_none()).then_some(()))
  })?;
  gone.ok_or(format!("{}: did not take the file", role.word()))?;
  open(role)?;
  println!("{}: forgot its partner", role.word());
  flash(role)
}

/// A test board that hung waits in the bootloader; then it gets its firmware
/// again.
fn freeze(role: Role) -> Result<()> {
  let word = role.word();
  let serial = boards::serial(role).ok_or(format!("{word}: not added yet"))?;
  port::send(role, 13)?;
  let start = Instant::now();
  let drive = || Ok(find(&serial)?.filter(|d| d.disk.is_some()));
  wait(60, drive)?.ok_or(format!("{word}: stays frozen"))?;
  println!(
    "{word}: restarted after {:.1} s",
    start.elapsed().as_secs_f32()
  );
  flash(role)
}

/// The serial number and the folder of its drive; asks for the drive.
fn open(role: Role) -> Result<(String, String)> {
  let word = role.word();
  let serial = boards::serial(role).ok_or(format!("{word}: not added yet"))?;
  // After a restart the drive comes a moment later than the board.
  let usable = |d: &Device| d.disk.is_some() || d.name == role.name();
  wait(10, || Ok(find(&serial)?.filter(usable)))?;
  let device = find(&serial)?.ok_or(format!("{word}: not plugged in"))?;
  if device.disk.is_none() {
    if device.name != role.name() {
      return Err(
        format!("{word}: runs {}, needs its drive", device.name).into(),
      );
    }
    port::send(role, 7)?;
  }
  let ready = || match find(&serial)? {
    Some(device) => drive(&device),
    None => Ok(None),
  };
  let (folder, info) =
    wait(20, ready)?.ok_or(format!("{word}: its drive does not appear"))?;
  if Role::of_drive(&info) != Some(role) {
    return Err(
      format!("{word}: the drive is of another kind of board").into(),
    );
  }
  Ok((serial, folder))
}

fn copy(folder: &str, file: &[u8]) -> std::io::Result<()> {
  File::create(Path::new(folder).join("NEW.UF2"))
    .and_then(|mut f| f.write_all(file).and_then(|()| f.sync_all()))
}

fn flash(role: Role) -> Result<()> {
  let word = role.word();
  let firmware = fs::read(role.file())?;
  let (serial, folder) = open(role)?;
  let start = Instant::now();
  // The board restarts with the last piece, often before the Mac is done, so
  // an error here says nothing. What counts is that the firmware runs.
  let written = copy(&folder, &firmware);
  runs(role, &serial, 30).map_err(|e| format!("{e} (copy: {written:?})"))?;
  println!("{word}: flashed in {:.1} s", start.elapsed().as_secs_f32());
  Ok(())
}

/// New firmware without the drive.
fn through_serial(role: Role) -> Result<()> {
  let word = role.word();
  let program = serial::program(&fs::read(role.file())?)?;
  let serial = boards::serial(role).ok_or(format!("{word}: not added yet"))?;
  let device = find(&serial)?.ok_or(format!("{word}: not plugged in"))?;
  if device.port.is_none() {
    if device.name != role.name() {
      return Err(format!("{word}: runs {}", device.name).into());
    }
    port::send(role, 7)?;
  }
  let start = Instant::now();
  // After a failure the board is still, or again, in its bootloader.
  for left in (0..4).rev() {
    let port = wait(20, || Ok(find(&serial)?.and_then(|d| d.port)))?
      .ok_or(format!("{word}: no serial port appears"))?;
    let done = serial::write(&port, &program);
    let done = done.and_then(|()| runs(role, &serial, 10));
    match done {
      Ok(()) => break,
      Err(error) if left == 0 => return Err(error),
      Err(error) => println!("{word}: {error}; trying again"),
    }
    sleep(Duration::from_secs(2));
  }
  println!("{word}: flashed in {:.1} s", start.elapsed().as_secs_f32());
  Ok(())
}

fn runs(role: Role, serial: &str, seconds: u64) -> Result<()> {
  let there = || {
    let device = find(serial)?;
    Ok(device.filter(|d| d.name == role.name() && d.disk.is_none()))
  };
  match wait(seconds, there)? {
    Some(_) => Ok(()),
    None => Err(format!("{}: the firmware does not show up", role.word()))?,
  }
}

fn check(seconds: u64) -> Result<()> {
  let ear = port::listen(Role::Xiao)?;
  // First the board stops every note that the Mac may have missed.
  sleep(Duration::from_secs(1));
  while ear.heard.try_recv().is_ok() {}
  sleep(Duration::from_secs(seconds));
  let heard: Vec<_> = ear.heard.try_iter().collect();
  drop(ear);
  let verdict = notes::judge(&heard);
  let [half, most, longest] = verdict.pauses;
  println!(
    "{} notes in {seconds} s; {} out of order; {} stuck; pauses: half \
     {half:.1} ms, 99 % {most:.1} ms, longest {longest:.1} ms",
    verdict.notes, verdict.wrong, verdict.stuck
  );
  match &port::ask(Role::Xiao, 1)?[..] {
    [_, _, connected, level, ..] => {
      println!("half connected: {}, battery {level} %", *connected == 1);
    }
    other => return Err(format!("strange answer {other:?}"))?,
  }
  for role in Role::ALL {
    let health = Health::ask(role)?;
    let start = if health.woken {
      ", woke from sleep"
    } else {
      ""
    };
    let [used, size] = health.stack;
    println!("{}: stack {used} of {size} bytes used{start}", role.word());
  }
  let enough = verdict.notes as u64 >= seconds * 10 - 5;
  if verdict.wrong > 0 || verdict.stuck > 0 || !enough {
    return Err("NOT good".into());
  }
  println!("good");
  Ok(())
}
