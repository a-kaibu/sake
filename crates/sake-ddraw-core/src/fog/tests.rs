use proptest::prelude::*;

use super::VertexFog;

fn fog(mode: u32, start: f32, end: f32) -> Option<VertexFog> {
    VertexFog::of(&[0, 0, 0, 0, mode, start.to_bits(), end.to_bits(), 0, 1])
}

#[test]
fn every_mode_is_linear_and_mode_zero_has_none() {
    assert_eq!(fog(0, 0.25, 0.75), None);
    for mode in 1..4 {
        assert_eq!(fog(mode, 0.25, 0.75), fog(3, 0.25, 0.75));
    }
}

#[test]
fn the_start_is_compared_before_the_end() {
    // guest/d3d6fog.golden の identity と reversed の三つの頂点。
    let ahead = fog(3, 0.25, 0.75).map(|fog| [0.125, 0.5, 0.875].map(|z| fog.factor(z)));
    let reversed = fog(3, 0.75, 0.25).map(|fog| [0.125, 0.5, 0.875].map(|z| fog.factor(z)));
    assert_eq!(ahead.map(|[near, _, far]| [near, far]), Some([255, 0]));
    assert_eq!(reversed, Some([255, 255, 0]));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_factor_never_grows_with_depth(start in 0.0f32..10.0, length in 0.01f32..10.0, z in -1.0f32..20.0, step in 0.0f32..5.0) {
        let fog = fog(3, start, start + length).ok_or(TestCaseError::fail("霧"))?;
        prop_assert!(fog.factor(z + step) <= fog.factor(z));
    }

    #[test]
    fn only_the_alpha_is_replaced(specular in any::<u32>(), z in -1.0f32..2.0) {
        let fog = fog(1, 0.25, 0.75).ok_or(TestCaseError::fail("霧"))?;
        prop_assert_eq!(fog.applied(specular, z) & 0x00ff_ffff, specular & 0x00ff_ffff);
    }
}
