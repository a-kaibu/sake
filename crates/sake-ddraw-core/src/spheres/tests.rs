use super::*;
use proptest::prelude::*;

const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
/// Direct3D 5・6 の装置が、箱が -1 から 1 のビューポートで作る行列。
const UNIT: [f32; 16] = [0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5, 0.5, 0.0, 1.0];

fn seventh() -> Planes {
    frustum(&IDENTITY.map(f32::to_bits), Volume::Clip)
}

fn sixth() -> Planes {
    frustum(&UNIT.map(f32::to_bits), Volume::Unit)
}

/// 変換なしの錐台は x と y が -1 から 1、z が 0 から 1。
#[test]
fn a_sphere_is_measured_against_each_plane() {
    let planes = seventh();
    let at = |center| visibility7(&planes, center, 0.25);
    assert_eq!(at([0.0, 0.0, 0.5]), 0);
    assert_eq!([at([-1.0, 0.0, 0.5]), at([1.0, 0.0, 0.5]), at([0.0, 1.0, 0.5]), at([0.0, -1.0, 0.5]), at([0.0, 0.0, 0.0]), at([0.0, 0.0, 1.0])], [1, 2, 4, 8, 0x10, 0x20]);
    assert_eq!([at([-3.0, 0.0, 0.5]), at([3.0, 0.0, 0.5]), at([0.0, 3.0, 0.5]), at([0.0, -3.0, 0.5]), at([0.0, 0.0, -3.0]), at([0.0, 0.0, 3.0])], [0x1001, 0x2002, 0x4004, 0x8008, 0x1_0010, 0x2_0020]);
}

/// Windows の答え (d3d6vb.golden の balls と edge)。
#[test]
fn a_sphere_is_answered_like_direct3d_6() {
    let planes = sixth();
    let at = |center, radius| visibility6(&planes, center, radius);
    assert_eq!([at([0.0, 0.0, 0.5], 0.25), at([3.0, 0.0, 0.5], 0.25), at([1.0, 0.0, 0.5], 0.5), at([0.0, -1.0, 0.0], 0.25), at([0.0, 0.0, -5.0], 1.0)], [0x1401, 0x1422, 0x1411, 0x501, 0x956]);
    assert_eq!([at([-1.5, 0.0, 0.5], 0.5), at([1.5, 0.0, 0.5], 0.5), at([0.0, 0.0, -0.5], 0.5), at([0.0, 0.0, 1.5], 0.5), at([0.0, 0.0, 0.5], -0.25), at([-2.0, 0.0, 0.5], -0.25)], [0x1405, 0x1411, 0x401, 0x1001, 0, 0xa]);
}

fn point() -> impl Strategy<Value = [f32; 3]> {
    [-4.0f32..4.0, -4.0f32..4.0, -4.0f32..4.0]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 外の面があるかは、どちらの版の答えでも同じ。
    #[test]
    fn both_versions_agree_on_what_is_outside(center in point(), radius in 0.0f32..2.0) {
        let older = visibility6(&sixth(), center, radius);
        let newer = visibility7(&seventh(), center, radius);
        for plane in 0..6u32 {
            prop_assert_eq!(older >> (2 + 2 * plane) & 3 == 2, newer >> (12 + plane) & 1 == 1);
        }
    }

    /// Direct3D 6 の全体の 2 ビットは、面の答えのうち大きいもの。
    #[test]
    fn the_whole_answer_is_the_worst_plane(center in point(), radius in -1.0f32..2.0) {
        let found = visibility6(&sixth(), center, radius);
        let mut worst = 0;
        for plane in 0..6u32 {
            worst = worst.max(found >> (2 + 2 * plane) & 3);
        }
        prop_assert_eq!(found & 3, worst);
    }
}
