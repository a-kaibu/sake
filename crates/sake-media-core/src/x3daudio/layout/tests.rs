use proptest::prelude::*;

use sake_cpu::ieee::Mode;
use sake_float::Floats;

use super::{PI, Speakers, TURN, sides, speakers};

/// Windows の初めの計算の環境。
fn floats() -> Floats {
    Floats::new(Mode::NEAREST, 0x027F)
}

/// 話者の並びのある配置。
fn masks() -> impl Strategy<Value = u32> {
    prop_oneof![Just(0x3u32), Just(0x33), Just(0x3F), Just(0x60F), Just(0x107), Just(0xFF), Just(0x63F)]
}

/// 角 `from` から `to` まで、一周の中で進む量。
fn ahead(from: f32, to: f32) -> f32 {
    let turn = f32::from_bits(TURN);
    let apart = libm::fmodf(to - from, turn);
    if apart < 0.0 { apart + turn } else { apart }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 挟む二つの話者は、方位の両側のそれぞれで最も近い。
    #[test]
    fn the_pair_is_the_nearest_on_each_side(mask in masks(), at in -1.0f32..1.0) {
        let floats = floats();
        let azimuth = at * f32::from_bits(PI);
        let Speakers::Around(around) = speakers(mask, false) else { return Err(TestCaseError::fail("話者の並びが無い")) };
        let (found, _) = sides(floats, around, floats.single(azimuth.to_bits()));
        let gap = |speaker: &u32| {
            let speaker = f32::from_bits(*speaker);
            (ahead(azimuth, speaker), ahead(speaker, azimuth))
        };
        let nearest_left = around.iter().map(|speaker| gap(speaker).0).fold(f32::MAX, f32::min);
        let nearest_right = around.iter().map(|speaker| gap(speaker).1).fold(f32::MAX, f32::min);
        let half = f32::from_bits(PI) - 0.001;
        if nearest_left < half && nearest_right < half {
            let (left, to_left) = found.left;
            let (right, to_right) = found.right;
            let angle = |index: u32| usize::try_from(index).ok().and_then(|index| around.get(index)).copied().ok_or_else(|| TestCaseError::fail("番号が並びの外"));
            prop_assert!((f32::from_bits(to_left.bits()) - nearest_left).abs() < 0.001, "{to_left:?} {nearest_left}");
            prop_assert!((f32::from_bits(to_right.bits()) - nearest_right).abs() < 0.001, "{to_right:?} {nearest_right}");
            prop_assert!((gap(&angle(left)?).0 - nearest_left).abs() < 0.001);
            prop_assert!((gap(&angle(right)?).1 - nearest_right).abs() < 0.001);
        }
    }
}

/// どの配置の方位も、左右で対称に並ぶ。
#[test]
fn layouts_are_mirrored_left_and_right() {
    for mask in [0x3, 0xB, 0x33, 0x3B, 0x3F, 0x60F, 0x107, 0xFF, 0x63F] {
        for centerless in [false, true] {
            let Speakers::Around(around) = speakers(mask, centerless) else { continue };
            for speaker in around.iter().filter(|speaker| **speaker != PI) {
                let mirrored = (-f32::from_bits(*speaker)).to_bits();
                assert!(around.iter().any(|other| *other == mirrored || f32::from_bits(*other).abs() < 1e-9 && f32::from_bits(*speaker).abs() < 1e-9), "{mask:#x} {speaker:#x}");
            }
        }
    }
}
