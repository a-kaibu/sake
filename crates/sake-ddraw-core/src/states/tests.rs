use proptest::prelude::*;
use sake_raster::fixed3d::Compare;
use sake_raster::soft3d::output::Factor;
use sake_raster::soft3d::paint::{Fill, FogTable};

use super::{alpha_test_of, blend_of, depth_compare_of, fill_of, fog_of, shading_of};

/// 全部 0 の 256 個の状態に、`set` の値を書いたもの。
fn states(set: &[(usize, u32)]) -> Vec<u32> {
    let mut states = vec![0; 256];
    for (index, value) in set {
        if let Some(slot) = states.get_mut(*index) {
            *slot = *value;
        }
    }
    states
}

/// 境の値と一様な値を混ぜた状態の値。
fn value() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..16, any::<u32>()]
}

#[test]
fn both_source_alpha_overrides_the_target() {
    let blend = |source| blend_of(&states(&[(27, 1), (19, source), (20, 1)])).map(|blend| (blend.source, blend.target));
    assert_eq!(blend(12), Some((Factor::SourceAlpha, Factor::InverseSourceAlpha)));
    assert_eq!(blend(13), Some((Factor::InverseSourceAlpha, Factor::SourceAlpha)));
    assert_eq!(blend(0), Some((Factor::One, Factor::Zero)));
}

#[test]
fn fill_and_depth_compare_read_their_states() {
    let fill = |mode| fill_of(&states(&[(8, mode)]));
    assert_eq!([0, 1, 2, 3, 4].map(fill), [Fill::Solid, Fill::Points, Fill::Edges, Fill::Solid, Fill::Solid]);
    let compare = |value| depth_compare_of(&states(&[(23, value)]));
    assert_eq!([1, 4, 8].map(compare), [Compare::Never, Compare::LessEqual, Compare::Always]);
    assert_eq!([0, 9, u32::MAX].map(compare), [Compare::LessEqual; 3]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 有効にしないかぎり、混ぜもアルファテストも霧も無い。
    #[test]
    fn nothing_without_its_switch(others in prop::collection::vec((0usize..256, value()), 0..12)) {
        let mut set = states(&others);
        for switch in [15, 27, 28] {
            set[switch] = 0;
        }
        prop_assert!(blend_of(&set).is_none() && alpha_test_of(&set).is_none() && fog_of(&set).is_none());
    }

    #[test]
    fn blend_factors_stay_known(source in value(), target in value()) {
        let blend = blend_of(&states(&[(27, 1), (19, source), (20, target)]));
        prop_assert!(blend.is_some());
        if let Some(blend) = blend && !matches!(source, 12 | 13) {
            prop_assert_eq!(blend.source, Factor::of(source).unwrap_or(Factor::One));
            prop_assert_eq!(blend.target, Factor::of(target).unwrap_or(Factor::Zero));
        }
    }

    #[test]
    fn fog_table_follows_its_mode(mode in value(), start: u32, color: u32) {
        let fog = fog_of(&states(&[(28, 1), (35, mode), (36, start), (34, color)]));
        prop_assert_eq!(fog.map(|fog| fog.color), Some(color));
        let kind = fog.map(|fog| match fog.table {
            FogTable::Vertex => 0,
            FogTable::Exponential { .. } => 1,
            FogTable::Squared { .. } => 2,
            FogTable::Linear { .. } => 3,
            FogTable::Clear => 4,
        });
        prop_assert_eq!(kind, Some(mode.min(4)));
    }

    #[test]
    fn shading_reads_two_switches(dither in value(), specular in value()) {
        let shading = shading_of(&states(&[(26, dither), (29, specular)]));
        prop_assert_eq!((shading.dither, shading.specular), (dither != 0, specular != 0));
    }

    /// 塗り方は 8 番の状態だけで決まり、点と線の外は塗りつぶす。
    #[test]
    fn the_fill_reads_one_switch(others in prop::collection::vec((0usize..256, value()), 0..12), mode in value(), short in 0usize..12) {
        let mut set = states(&others);
        set[8] = mode;
        let expected = match mode {
            1 => Fill::Points,
            2 => Fill::Edges,
            _ => Fill::Solid,
        };
        prop_assert_eq!(fill_of(&set), expected);
        prop_assert_eq!(fill_of(&set[..short]), if short > 8 { expected } else { Fill::Solid });
    }
}
