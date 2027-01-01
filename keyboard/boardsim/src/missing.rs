//! Instructions of the Cortex-M4 that the firmware uses and the emulator
//! does not know.

use zmu_cortex_m::Processor;
use zmu_cortex_m::core::register::{BaseReg, Reg};

fn bytes(a: u32, b: u32, f: impl Fn(u8, u8) -> u8) -> u32 {
  let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
  u32::from_le_bytes(std::array::from_fn(|i| f(a[i], b[i])))
}

/// The 12 bits that stand for a 32-bit constant.
fn constant(twelve: u32) -> u32 {
  let byte = twelve & 0xFF;
  match twelve >> 8 {
    0 => byte,
    1 => byte * 0x0001_0001,
    2 => byte * 0x0100_0100,
    3 => byte * 0x0101_0101,
    _ => (0x80 | byte & 0x7F).rotate_right(twelve >> 7),
  }
}

/// The result, from the two halves of the instruction and the values of its
/// registers n and m. `None`: not one of these.
fn result(first: u16, second: u16, n: u32, m: u32) -> Option<u32> {
  // ORN with a constant, flags left alone; from register 15 it is MVN.
  if first & 0xFBF0 == 0xF060 && first & 15 != 15 && second & 0x8000 == 0 {
    let twelve = u32::from(first >> 10 & 1) << 11
      | u32::from(second >> 12 & 7) << 8
      | u32::from(second & 0xFF);
    return Some(n | !constant(twelve));
  }
  // SMMUL and SMMULR: the upper half of a product.
  if first & 0xFFF0 == 0xFB50 && second & 0xF0E0 == 0xF000 {
    let all = i64::from(n.cast_signed()) * i64::from(m.cast_signed());
    let round = i64::from(second >> 4 & 1) << 31;
    return Some(((all + round) >> 32) as u32);
  }
  let signed = |f: fn(i8, i8) -> i8| {
    bytes(n, m, |a, b| {
      f(a.cast_signed(), b.cast_signed()).cast_unsigned()
    })
  };
  if first & 0xFFF0 == 0xEAC0 {
    let shift = u32::from(second >> 12 & 7) << 2 | u32::from(second >> 6 & 3);
    // PKHBT; the other one is PKHTB.
    return (second & 0x8030 == 0)
      .then(|| n & 0xFFFF | m << shift & 0xFFFF_0000);
  }
  let turned = m.rotate_right(u32::from(second >> 4 & 3) * 8);
  Some(match (first & 0xFFF0, second & 0xF0F0) {
    (0xFA80, 0xF010) => signed(i8::saturating_add),
    (0xFAC0, 0xF010) => signed(i8::saturating_sub),
    (0xFA80, 0xF050) => bytes(n, m, u8::saturating_add),
    (0xFAC0, 0xF050) => bytes(n, m, u8::saturating_sub),
    // The long forms of REV, REV16 and REVSH; then RBIT.
    (0xFA90, 0xF080) => m.swap_bytes(),
    (0xFA90, 0xF090) => m.swap_bytes().rotate_left(16),
    (0xFA90, 0xF0B0) => {
      i32::from((m as u16).swap_bytes().cast_signed()).cast_unsigned()
    }
    (0xFA90, 0xF0A0) => m.reverse_bits(),
    // UXTAH
    (0xFA10, 0xF080..=0xF0B0) if first & 15 != 15 => {
      n.wrapping_add(turned & 0xFFFF)
    }
    // UXTB16
    (0xFA30, 0xF080..=0xF0B0) if first & 15 == 15 => turned & 0x00FF_00FF,
    _ => return None,
  })
}

fn register(n: u16) -> Reg {
  Reg::from((n & 15) as u8)
}

/// Does the instruction if it is one of these.
pub fn step(processor: &mut Processor, first: u16, second: u16) -> bool {
  let orn = first & 0xFBF0 == 0xF060;
  let known = first >> 8 == 0xFA || matches!(first >> 4, 0xEAC | 0xFB5);
  if !known && !orn {
    return false;
  }
  let n = processor.get_r(register(first));
  let m = processor.get_r(register(second));
  let Some(value) = result(first, second, n, m) else {
    return false;
  };
  assert_eq!(
    processor.get_itstate(),
    0,
    "a conditional {first:x} {second:x}"
  );
  processor.set_r(register(second >> 8), value);
  processor.add_pc(4);
  processor.cycle_count += 1;
  processor.instruction_count += 1;
  true
}

#[cfg(test)]
mod tests {
  use super::result;

  #[test]
  fn results() {
    let (n, m) = (0x01F0_7F80, 0x0220_0190);
    let is = |first, second, want| {
      let got = result(first, second, n, m);
      assert_eq!(got, Some(want), "{first:x} {second:x}: {got:x?}");
    };
    is(0xFA82, 0xF256, 0x03FF_80FF);
    is(0xFAC2, 0xF256, 0x00D0_7E00);
    is(0xFA82, 0xF216, 0x0310_7F80);
    is(0xFA96, 0xF2A6, 0x0980_0440);
    is(0xFA96, 0xF286, 0x9001_2002);
    is(0xFA96, 0xF296, 0x2002_9001);
    is(0xFA96, 0xF2B6, 0xFFFF_9001);
    is(0xFA12, 0xF286, 0x01F0_7F80 + 0x0190);
    is(0xFA3F, 0xF286, 0x0020_0090);
    is(0xFA3F, 0xF296, 0x0002_0001);
    is(0xEAC2, 0x0206, 0x0220_7F80);
    is(0xEAC2, 0x4206, (0x0220_0190 << 16) | 0x7F80);
    is(
      0xFB52,
      0xF406,
      ((0x01F0_7F80_u64 * 0x0220_0190) >> 32) as u32,
    );
    assert_eq!(result(0xFB52, 0xF406, !11, 0x2AAA_AAAB), Some(!2));
    assert_eq!(result(0xFB52, 0xF416, 3, 0x8000_0000), Some(!0));
    is(0xF062, 0x047F, 0xFFFF_FF80);
    is(0xF062, 0x4400, 0x7FFF_FFFF);
    assert_eq!(result(0xFA82, 0xF246, n, m), None, "uadd8 is known");
  }
}
