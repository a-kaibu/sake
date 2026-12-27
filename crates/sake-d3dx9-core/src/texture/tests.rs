//! テクスチャの形式と大きさを直す規則の性質。

use proptest::prelude::*;

use super::{DEFAULT, Extent, FORMATS, Fit, Kind, Limits, PREFERENCES, Question, Storage, Supported, Traits, adjusted, choose, next_question, refused, scratch_format};
use crate::samples::config;

/// 表の中の形式と、表に無い値。
fn formats() -> impl Strategy<Value = u32> {
    prop_oneof![proptest::sample::select(&FORMATS[..]), Just(0u32), any::<u32>()]
}

fn supported() -> impl Strategy<Value = Supported> {
    (0u64..1 << 57).prop_map(Supported)
}

/// 装置の限り。最大の辺は 2 の冪 (実機の装置)。
fn limits() -> impl Strategy<Value = Limits> {
    let power = (0u32..15).prop_map(|bits| 1u32 << bits);
    let aspect = prop_oneof![Just(0u32), (0u32..14).prop_map(|bits| 1u32 << bits)];
    let flags = [0x2u32, 0x20, 0x100, 0x4000, 0x8000, 0x1_0000, 0x2_0000, 0x4_0000];
    let texture = proptest::sample::subsequence(flags.to_vec(), 0..=flags.len()).prop_map(|flags| flags.iter().fold(0, |all, flag| all | flag));
    (texture, power.clone(), power.clone(), power, aspect)
        .prop_map(|(texture, max_width, max_height, max_volume, max_aspect)| Limits { texture, max_width, max_height, max_volume, max_aspect })
}

fn extent() -> impl Strategy<Value = Extent> {
    let side = || prop_oneof![Just(0u32), Just(DEFAULT), 1u32..20000];
    (side(), side(), side(), prop_oneof![0u32..20, Just(DEFAULT)]).prop_map(|(width, height, depth, mips)| Extent { width, height, depth, mips })
}

fn kinds() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Kind::Flat), Just(Kind::Cube), Just(Kind::Volume)]
}

/// 代わりの順は自分を含まず、同じ番号を二度持たない。
#[test]
fn the_preferences_are_lists_of_other_formats() {
    for (number, ranked) in (0u8..).zip(PREFERENCES) {
        assert!(!ranked.contains(&number), "{number}");
        for (at, other) in ranked.iter().enumerate() {
            assert!(usize::from(*other) < FORMATS.len(), "{number}");
            assert!(!ranked.iter().skip(at).skip(1).any(|later| later == other), "{number}");
        }
    }
}

proptest! {
    #![proptest_config(config())]

    /// 使える形式を頼めば、そのまま使う。
    #[test]
    fn a_supported_request_is_kept(number in 0u32..57, supported in supported()) {
        let requested = FORMATS.get(usize::try_from(number)?).copied();
        prop_assert!(requested.is_some());
        let requested = requested.unwrap_or_default();
        let with = supported.with(number);
        prop_assert!(with.has(number));
        prop_assert_eq!(choose(requested, with), Some(requested));
    }

    /// 選ぶのは使える形式だけ。
    #[test]
    fn the_choice_is_supported(requested in formats(), supported in supported()) {
        if let Some(chosen) = choose(requested, supported) {
            prop_assert!((0u32..).zip(FORMATS).any(|(number, format)| format == chosen && supported.has(number)));
        }
    }

    /// 聞く順は表の順で、使える頼んだ形式でだけ早く終わる。
    #[test]
    fn the_walk_stops_at_a_supported_request(number in 0u32..57, accepted in any::<bool>(), requested in formats()) {
        let asked = FORMATS.get(usize::try_from(number)?).copied() == Some(requested);
        let next = next_question(Question { requested, number }, accepted);
        if accepted && asked || number == 56 {
            prop_assert_eq!(next, None);
        } else {
            prop_assert_eq!(next, number.checked_add(1));
        }
    }

    /// 直した大きさをもう一度直しても変わらない。
    #[test]
    fn adjusting_twice_changes_nothing(kind in kinds(), asked in extent(), limits in limits(), format in formats(), usage in any::<u32>(), scratch in any::<bool>()) {
        let fit = if scratch { Fit::Scratch } else { Fit::Device(limits) };
        // キューブは段を幅と高さの限りから決めて高さを返すので、限りが同じ装置だけ (実機の装置は同じ)。
        prop_assume!(kind != Kind::Cube || limits.max_width == limits.max_height);
        let once = adjusted(kind, asked, Traits { usage: usage & !0x400, format }, fit);
        // 塊の形式の辺の 4 は、最大の辺か比が 4 より小さいと限りを超える。
        prop_assume!(limits.max_width >= 4 && limits.max_height >= 4 && limits.max_volume >= 4 && (limits.max_aspect == 0 || limits.max_aspect >= 4));
        // 条件つきの装置は段を 1 にするので、直した値で頼み直すと辺を 2 の冪にしないまま残る。
        prop_assert_eq!(adjusted(kind, once, Traits { usage: usage & !0x400, format }, fit), once);
    }

    /// 段の数は 1 以上で、大きさから決まる数まで (自動で作るときは 0 か 1)。
    #[test]
    fn the_levels_fit_the_size(kind in kinds(), asked in extent(), limits in limits(), format in formats(), usage in any::<u32>()) {
        prop_assume!(kind != Kind::Cube || limits.max_width == limits.max_height);
        let result = adjusted(kind, asked, Traits { usage, format }, Fit::Device(limits));
        if usage & 0x400 == 0 {
            let longest = result.width.max(result.height).max(result.depth);
            prop_assert!(result.mips >= 1 && u64::from(longest).checked_shr(result.mips.saturating_sub(1)).is_some_and(|left| left >= u64::from(longest.min(1))));
        } else {
            prop_assert!(result.mips <= 1);
        }
    }

    /// 条件つきで 2 の冪でなくてよい装置では、2 の冪でない辺があれば段は 1。
    #[test]
    fn uneven_sides_have_one_level(kind in kinds(), asked in extent(), limits in limits(), format in formats(), usage in any::<u32>()) {
        let limits = Limits { texture: limits.texture | 0x100, ..limits };
        let result = adjusted(kind, asked, Traits { usage, format }, Fit::Device(limits));
        if ![result.width, result.height, result.depth].iter().all(|side| side.is_power_of_two()) {
            prop_assume!(kind != Kind::Cube || limits.max_width == limits.max_height);
            prop_assert_eq!(result.mips, 1);
        }
    }

    /// 断るのは、書くだけの使い方 (8) と、scratch (3) より大きい置き場だけ。
    #[test]
    fn write_only_and_unknown_pools_are_refused(usage in any::<u32>(), pool in prop_oneof![0u32..6, any::<u32>()]) {
        let (plain, write_only) = (refused(Storage { usage: usage & !8, pool }), refused(Storage { usage: usage | 8, pool }));
        prop_assert_eq!(plain, pool >= 4);
        prop_assert!(write_only);
    }

    /// scratch の形式は、頼まれていない (0) ときだけ A8R8G8B8 (21) になる。
    #[test]
    fn scratch_keeps_every_named_format(requested in formats()) {
        prop_assert_eq!(scratch_format(requested), if requested == 0 { 21 } else { requested });
    }
}
