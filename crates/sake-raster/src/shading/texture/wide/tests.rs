use proptest::prelude::*;

use crate::shading::paint::Slab;
use super::super::{Octets, Sheet, Texels};
use super::*;

/// 半精度の値を、指数と仮数から別の道で求める。
fn expected(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let two = |power: i32| (0..power.unsigned_abs()).fold(1.0f32, |made, _| if power < 0 { made / 2.0 } else { made * 2.0 });
    let power = i32::from(bits >> 10 & 31);
    let rest = f32::from(bits & 0x3FF);
    if power == 0 { sign * rest * two(-24) } else { sign * (1.0 + rest / 1024.0) * two(power.wrapping_sub(15)) }
}

#[test]
fn every_half_keeps_its_value() {
    for bits in 0..=u16::MAX {
        let made = half(bits);
        if bits & 0x7C00 == 0x7C00 {
            assert_eq!(made.to_bits() & 0x007F_FFFF, u32::from(bits & 0x3FF) << 13);
            assert_eq!(made.to_bits() & 0x7F80_0000, 0x7F80_0000);
            assert_eq!(made.is_sign_negative(), bits & 0x8000 != 0);
        } else {
            assert_eq!(made.to_bits(), expected(bits).to_bits(), "{bits:#06x}");
        }
    }
}

#[test]
fn srgb_values_rise_from_nothing_to_one() {
    assert_eq!(linear(0), 0.0);
    assert_eq!(linear(u8::MAX), 1.0);
    for value in 1..=u8::MAX {
        assert!(linear(value) > linear(value - 1));
    }
}

const FORMS: [Wide; 13] = [
    Wide::SrgbRgba, Wide::SrgbBgra, Wide::Ten, Wide::Eleven, Wide::Word1, Wide::Word2, Wide::Word4,
    Wide::Half1, Wide::Half2, Wide::Half4, Wide::Single1, Wide::Single2, Wide::Single4,
];

proptest! {
    #[test]
    fn every_wide_form_reads_its_own_bytes(raw in any::<[u8; 16]>(), noise in any::<[u8; 16]>(), form in proptest::sample::select(FORMS.to_vec())) {
        let mut other = noise;
        other[..form.size()].copy_from_slice(&raw[..form.size()]);
        let made = form.read(raw).map(f32::to_bits);
        prop_assert_eq!(made, form.read(other).map(f32::to_bits));
        for ((value, present), missing) in made.into_iter().zip(form.present()).zip([0.0f32, 0.0, 0.0, 1.0]) {
            prop_assert!(present || value == missing.to_bits());
        }
    }
}

const BYTES: [Octets; 6] = [Octets::Rgba, Octets::Bgra, Octets::Bgrx, Octets::Alpha, Octets::Red, Octets::Pair];

proptest! {
    #[test]
    fn narrow_forms_fill_what_they_lack(bytes in any::<[u8; 4]>(), kind in proptest::sample::select(BYTES.to_vec())) {
        let sheet = Sheet { bytes: &bytes, surface: Slab { offset: 0, row: 4, width: 1, height: 1 } };
        let present = Texels::Octets(kind).present();
        for ((part, present), missing) in sheet.octets(kind, 0, 0).into_iter().zip(present).zip([0, 0, 0, u8::MAX]) {
            prop_assert!(present || part == missing || (kind == Octets::Alpha && part == 0));
        }
        prop_assert_eq!(kind.narrow(), present.iter().filter(|present| **present).count() < 3);
        let wide = sheet.wide(Wide::Single1, 0, 0);
        prop_assert_eq!(wide.map(f32::to_bits), [u32::from_le_bytes(bytes), 0, 0, 1.0f32.to_bits()]);
    }
}

proptest! {
    #[test]
    fn mixing_keeps_no_small_values(a in any::<u32>(), b in any::<u32>()) {
        let made = super::super::mixing::arithmetic(f32::from_bits(a), f32::from_bits(b), |a, b| a - b);
        prop_assert!(!made.is_subnormal());
    }
}
