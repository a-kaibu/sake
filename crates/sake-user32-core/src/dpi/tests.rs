//! 意識の文脈の値と、DPI ごとの寸法の性質。

use proptest::prelude::*;
use sake_winapi::args::Flags;

use super::context::{Context, Level};
use super::metrics::{Dpi, SCREEN_DPI};
use super::sizes::frame;

/// 測った有効な文脈の値。
const MEASURED: [u32; 7] = [0x6010, 0x6011, 0x12, 0x22, 0x4000_6010, 0x9011, 0xC011];

#[test]
fn the_pseudo_handles_name_the_five_contexts() {
    let named: Vec<_> = (1..=5u32).map(|back| Context::of(0u32.wrapping_sub(back)).map(Context::raw)).collect();
    assert_eq!(named, [0x6010, 0x6011, 0x12, 0x22, 0x4000_6010].map(Some));
    assert_eq!(Context::of(0u32.wrapping_sub(6)), None);
}

#[test]
fn every_scaled_metric_matches_the_screen_values_at_96() {
    let screen = [(4, 23), (11, 32), (13, 32), (15, 20), (28, 136), (30, 36), (32, 4), (92, 4)];
    for (index, value) in screen {
        assert_eq!(Dpi::SCREEN.metric(index), Some(value), "番号 {index}");
    }
    assert_eq!(Dpi::SCREEN.metric(0), None);
}

#[test]
fn the_frames_match_the_measured_ones() {
    let overlapped = (Flags(0x00CF_0000), Flags(0));
    let at = |major| frame(Dpi::SCREEN, major, overlapped, false).map(|insets| (insets.border, insets.top));
    assert_eq!(at(6), Ok((8, 31)));
    assert_eq!(at(4), Ok((8, 31)));
    assert!(at(3).is_err());
}

proptest! {
    #[test]
    fn equality_ignores_only_the_inherited_mark(pick in 0..MEASURED.len(), other in 0..MEASURED.len()) {
        let raw = MEASURED.get(pick).copied().expect("番目は表の中");
        let context = Context::of(raw).expect("測った値");
        let marked = Context::of(context.inherited()).expect("印を付けた値も有効");
        prop_assert!(marked.is_inherited());
        prop_assert!(!context.is_inherited());
        prop_assert!(context.same(marked));
        prop_assert_eq!(marked.plain(), context);
        prop_assert_eq!(marked.dpi(), context.dpi());
        let second = Context::of(MEASURED.get(other).copied().expect("番目は表の中")).expect("測った値");
        prop_assert_eq!(context.same(second), pick == other);
    }

    #[test]
    fn a_context_is_read_from_its_own_value(raw in any::<u32>()) {
        if let Some(context) = Context::of(raw) {
            let again = Context::of(context.raw());
            prop_assert_eq!(again, Some(context));
            let zero_dpi = context.level() == Level::PerMonitor;
            prop_assert_eq!(context.dpi() == 0, zero_dpi);
        }
    }

    #[test]
    fn scaled_sizes_grow_with_the_dpi(dpi in 1u32..480) {
        let (small, large) = (Dpi::measured(dpi).expect("測った DPI"), Dpi::measured(dpi.saturating_add(1)).expect("測った DPI"));
        prop_assert!(small.scale(100) <= large.scale(100));
        prop_assert!(small.caption() <= large.caption());
        prop_assert!(small.captioned_frame() <= large.captioned_frame());
        prop_assert!(small.caption_button() <= large.caption_button());
        let stepped = small.stepped();
        let expected = if stepped { small.scale(75) } else { 75 };
        prop_assert_eq!(small.scale_stepped(75), expected);
        prop_assert_eq!(small.metric(4), Some(small.caption()));
        prop_assert_eq!(small.get() == SCREEN_DPI, dpi == SCREEN_DPI);
    }
}
