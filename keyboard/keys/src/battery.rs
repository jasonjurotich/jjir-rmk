//! Battery level from its voltage, with the same curve and the same average
//! as my ZMK build, so that the levels of
//! both firmwares can be compared.

/// Millivolts and percent of a lithium cell under a light load.
const CURVE: [(u32, u32); 21] = [
  (4200, 100),
  (4150, 95),
  (4110, 90),
  (4080, 85),
  (4020, 80),
  (3980, 75),
  (3950, 70),
  (3910, 65),
  (3870, 60),
  (3850, 55),
  (3840, 50),
  (3820, 45),
  (3800, 40),
  (3790, 35),
  (3770, 30),
  (3750, 25),
  (3730, 20),
  (3710, 15),
  (3690, 10),
  (3610, 5),
  (3400, 0),
];

/// A jump this big is the cable, not the radio: believe it at once.
const CABLE: u32 = 150;

pub fn percent(millivolts: u32) -> u8 {
  if millivolts >= CURVE[0].0 {
    return 100;
  }
  for pair in CURVE.windows(2) {
    let ((high, more), (low, less)) = (pair[0], pair[1]);
    if millivolts >= low {
      let part = (millivolts - low) * (more - less) / (high - low);
      return (less + part) as u8;
    }
  }
  0
}

/// Smooths the voltage: one measurement during a burst of the radio must not
/// move the level.
#[derive(Default)]
pub struct Average(Option<u32>);

impl Average {
  /// Takes a new measurement and returns the average, in millivolts.
  pub fn add(&mut self, new: u32) -> u32 {
    let average = match self.0 {
      Some(old) if old.abs_diff(new) <= CABLE => (old * 3 + new) / 4,
      _ => new,
    };
    self.0 = Some(average);
    average
  }
}

#[cfg(test)]
mod tests {
  use super::{Average, percent};

  #[test]
  fn full_empty_and_between() {
    for (mv, want) in [
      (0, 0),
      (3400, 0),
      (3610, 5),
      (3820, 45),
      (3886, 62),
      (3890, 62),
      (4068, 84),
      (4199, 99),
      (4200, 100),
      (5100, 100),
    ] {
      assert_eq!(percent(mv), want, "{mv} mV");
    }
    assert!((3300..4300).all(|mv| percent(mv) <= percent(mv + 1)));
  }

  #[test]
  fn one_dip_hardly_counts_but_the_cable_does() {
    let mut average = Average::default();
    assert_eq!(average.add(3900), 3900);
    assert_eq!(average.add(3860), 3890);
    assert_eq!(average.add(3900), 3892);
    assert_eq!(average.add(4200), 4200);
    assert_eq!(average.add(3900), 3900);
  }
}
