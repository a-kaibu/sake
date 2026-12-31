//! 小さな関数の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use super::super::Hgdi;
use super::super::calls::tests::One;

use super::*;
use crate::dc::Value;

const AT: u32 = 0x1000;

fn memory() -> BTreeMap<u32, u8> {
    (AT..AT + 32).map(|at| (at, 0)).collect()
}

fn lent<'a>(dcs: &'a mut One, memory: &'a mut BTreeMap<u32, u8>) -> Origin<'a> {
    Origin { dcs, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

fn dcs() -> One {
    One(Attributes::new(Hgdi(9)))
}

fn bytes_at<const N: usize>(memory: &BTreeMap<u32, u8>) -> [u8; N] {
    std::array::from_fn(|at| u32::try_from(at).ok().and_then(|at| memory.get(&AT.wrapping_add(at))).copied().unwrap_or(0))
}

/// 範囲の中の構造体のバイト。
fn taken() -> impl Strategy<Value = [u8; 24]> {
    let gamma = 1344..=65000_u16;
    let level = -100..=100_i16;
    ((any::<u16>(), 0..=8_u16, [gamma.clone(), gamma.clone(), gamma]), (0..=4000_u16, 6000..=10000_u16), [level.clone(), level.clone(), level.clone(), level]).prop_map(
        |((flags, illuminant, [red, green, blue]), (black, white), levels)| {
            let words = [24, flags, illuminant, red, green, blue, black, white].into_iter().chain(levels.map(i16::cast_unsigned));
            let mut bytes = [0; 24];
            for (slot, word) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(words) {
                *slot = word.to_le_bytes();
            }
            bytes
        },
    )
}

proptest! {
    #[test]
    fn a_taken_adjustment_is_read_back(bytes in taken()) {
        let got = ColorAdjustment::parse(bytes).map(ColorAdjustment::bytes);
        let mut kept = bytes;
        if let Some([low, high]) = kept.get_mut(2..4) {
            *low &= 3;
            *high = 0;
        }
        prop_assert_eq!(got, Some(kept));
    }

    #[test]
    fn a_wrong_size_is_refused(bytes in taken(), size in any::<u16>()) {
        let mut changed = bytes;
        if let Some(head) = changed.get_mut(..2) {
            head.copy_from_slice(&size.to_le_bytes());
        }
        prop_assert_eq!(ColorAdjustment::parse(changed).is_some(), size == 24);
    }

    #[test]
    fn the_mapper_flag_picks_the_aspect(dc in 0..3_u32, flags in prop_oneof![0..3_u32, any::<u32>()]) {
        let (mut table, mut bytes) = (dcs(), memory());
        let set = set_mapper_flags(lent(&mut table, &mut bytes), (Hdc(dc), Number(flags))).map(|answer| answer.value);
        let held = dc == 1 && flags <= 1;
        prop_assert_eq!(set, Ok(if held { 0 } else { u32::MAX }));
        let got = get_aspect_ratio_filter_ex(lent(&mut table, &mut bytes), (Hdc(1), Va::new(AT))).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(1));
        let side = if held && flags == 1 { 96_u32 } else { 0 };
        prop_assert_eq!(bytes_at::<4>(&bytes), side.to_le_bytes());
    }

    #[test]
    fn a_set_adjustment_is_told(dc in 0..3_u32, input in taken()) {
        let (mut table, mut bytes) = (dcs(), memory());
        for (at, byte) in (AT..).zip(input) {
            bytes.insert(at, byte);
        }
        let set = set_color_adjustment(lent(&mut table, &mut bytes), (Hdc(dc), Va::new(AT))).map(|answer| answer.value);
        prop_assert_eq!(set, Ok(u32::from(dc == 1)));
        let got = get_color_adjustment(lent(&mut table, &mut bytes), (Hdc(1), Va::new(AT))).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(1));
        let want = ColorAdjustment::parse(input).filter(|_| dc == 1).map_or_else(|| ColorAdjustment::NEUTRAL.bytes(), ColorAdjustment::bytes);
        prop_assert_eq!(bytes_at::<24>(&bytes), want);
        let changed = want != ColorAdjustment::NEUTRAL.bytes();
        table.0.replace(Value::Stretch, 4);
        prop_assert_eq!(table.0.drawing_stretch().is_err(), changed);
    }

    #[test]
    fn only_a_dc_is_cancelled(dc in any::<u32>()) {
        let (mut table, mut bytes) = (dcs(), memory());
        let got = cancel_dc(lent(&mut table, &mut bytes), (Hdc(dc),)).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(u32::from(dc == 1)));
    }
}
