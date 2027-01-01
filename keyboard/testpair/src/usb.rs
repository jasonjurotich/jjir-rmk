//! What is plugged in: boards by the serial number of their chip, and the
//! drives of boards that wait for new firmware.

use std::process::Command;

use crate::Result;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
  pub name: String,
  pub serial: String,
  /// `disk4`, if it shows a drive.
  pub disk: Option<String>,
  /// `/dev/cu...`, if it has a serial port: only the bootloader does.
  pub port: Option<String>,
}

pub fn devices() -> Result<Vec<Device>> {
  let list = ["-r", "-c", "IOUSBHostDevice", "-l", "-w0"];
  let out = Command::new("/usr/sbin/ioreg").args(list).output()?;
  Ok(parse(&String::from_utf8_lossy(&out.stdout)))
}

/// The folder of a drive.
pub fn folder(disk: &str) -> Result<Option<String>> {
  let out = Command::new("/sbin/mount").output()?;
  let list = String::from_utf8_lossy(&out.stdout).into_owned();
  Ok(mounted(&list, disk))
}

fn mounted(list: &str, disk: &str) -> Option<String> {
  let start = format!("/dev/{disk} on ");
  let line = list.lines().find_map(|l| l.strip_prefix(&start))?;
  Some(line.rsplit_once(" (")?.0.to_string())
}

/// Every line `+-o` begins a node, deeper ones belong to it. A hub shows its
/// devices again, so the same one can come twice.
fn parse(tree: &str) -> Vec<Device> {
  let mut all: Vec<Device> = vec![];
  // Depth of the devices around the current line, and their places in `all`.
  let mut around: Vec<(usize, usize)> = vec![];
  let mut own = false;
  for line in tree.lines() {
    if let Some(depth) = line.find("+-o ") {
      around.retain(|(d, _)| *d < depth);
      own = line.contains("<class IOUSBHostDevice,");
      if own {
        around.push((depth, all.len()));
        all.push(Device::default());
      }
      continue;
    }
    let Some((_, place)) = around.last() else {
      continue;
    };
    let device = &mut all[*place];
    let Some((key, value)) = line.split_once("\" = ") else {
      continue;
    };
    let value = value.trim_matches('"').to_string();
    match key.rsplit('"').next() {
      Some("USB Product Name") if own => device.name = value,
      Some("USB Serial Number") if own => device.serial = value,
      // The whole drive comes before its parts.
      Some("BSD Name") if value.starts_with("disk") => {
        device.disk.get_or_insert(value);
      }
      Some("IOCalloutDevice") => device.port = Some(value),
      _ => {}
    }
  }
  all.retain(|d| !d.serial.is_empty());
  all.sort_by(|a, b| a.serial.cmp(&b.serial));
  all.dedup();
  all
}

#[cfg(test)]
mod tests {
  use super::*;

  const TREE: &str = r#"
+-o USB2.0 Hub@00100000  <class IOUSBHostDevice, id 0x1, registered>
  | {
  |   "USB Product Name" = "USB2.0 Hub"
  | }
  | 
  +-o XIAO nRF52840 Sense@00110000  <class IOUSBHostDevice, id 0x2>
  | | {
  | |   "USB Product Name" = "XIAO nRF52840 Sense"
  | |   "USB Serial Number" = "AAAA"
  | | }
  | +-o UF2@2  <class IOUSBHostInterface, id 0x3>
  |   | {
  |   |   "USB Product Name" = "other"
  |   | }
  |   +-o cdc  <class IOSerialBSDClient, id 0x6>
  |   |   {
  |   |     "IOCalloutDevice" = "/dev/cu.usbmodem1"
  |   |   }
  |   +-o Adafruit nRF UF2 Media  <class IOMedia, id 0x4>
  |       {
  |         "BSD Name" = "disk7"
  |       }
  |     +-o part  <class IOMedia, id 0x4>
  |         {
  |           "BSD Name" = "disk7s1"
  |         }
  +-o Corne TEST@00120000  <class IOUSBHostDevice, id 0x5>
      {
        "USB Product Name" = "Corne TEST"
        "USB Serial Number" = "BBBB"
      }
"#;

  #[test]
  fn finds_boards_and_drives() {
    let twice = format!("{TREE}{TREE}");
    let device = |name: &str, serial: &str, disk: Option<&str>| Device {
      name: name.into(),
      serial: serial.into(),
      disk: disk.map(Into::into),
      port: disk.map(|_| "/dev/cu.usbmodem1".into()),
    };
    let want = [
      device("XIAO nRF52840 Sense", "AAAA", Some("disk7")),
      device("Corne TEST", "BBBB", None),
    ];
    assert_eq!(parse(&twice), want);
  }

  #[test]
  fn finds_the_folder() {
    let list = "/dev/disk3s1 on / (apfs)\n\
                /dev/disk7 on /Volumes/XIAO BOOT (msdos, local)\n";
    assert_eq!(mounted(list, "disk7").unwrap(), "/Volumes/XIAO BOOT");
    assert_eq!(mounted(list, "disk8"), None);
  }
}
