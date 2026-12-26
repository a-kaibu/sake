//! 腕の回転と距離の曲線の直線。演算の順は DLL の作りごとに実機のもの。

use sake_float::Single;

use super::build::{Build, Opening};
use super::scene::Vector;

/// 音源の位置から見た、軸 `top` の周りに角の余弦 `cos` と正弦 `sin` だけ回した腕 `arm` の先の位置。
///
/// # 契約
/// - 後: `position` に回した腕を足した位置。積と和の順は DLL の作りごとに実機のもの @test(sake::guests x3dscene::the_default_host_matches_windows) @test(no_turn_leaves_the_arm_where_it_is)
///
/// 篩型で絞らない: 整数を受け取らず返さない
pub fn turned(build: Build, [ux, uy, uz]: Vector, (cos, sin): (Single, Single), [rx, ry, rz]: Vector, [px, py, pz]: Vector) -> Vector {
    let rest = cos.like(sake_float::ONE) - cos;
    let (across_x, across_y, across_z) = (ux * sin, uy * sin, uz * sin);
    match build {
        Build::X87 => {
            let (xy, xz, yz) = (uy * ux * rest, ux * uz * rest, uy * uz * rest);
            let (xx, yy, zz) = (ux * ux * rest + cos, uy * uy * rest + cos, uz * uz * rest + cos);
            [
                xx * rx + (xy - across_z) * ry + (across_y + xz) * rz + px,
                yy * ry + (yz - across_x) * rz + (across_z + xy) * rx + py,
                zz * rz + (across_x + yz) * ry + (xz - across_y) * rx + pz,
            ]
        }
        Build::Sse2 => {
            let (part_x, part_y, part_z) = (ux * rest, uy * rest, uz * rest);
            let (xy, xz, yz) = (uy * part_x, part_x * uz, part_y * uz);
            let (xx, yy, zz) = (ux * part_x + cos, part_y * uy + cos, part_z * uz + cos);
            [
                xx * rx + (xy - across_z) * ry + (across_y + xz) * rz + px,
                yy * ry + (across_z + xy) * rx + (yz - across_x) * rz + py,
                (across_x + yz) * ry + (xz - across_y) * rx + zz * rz + pz,
            ]
        }
    }
}

/// 二点 `near` と `far` (距離と値) を結ぶ直線の、距離 `at` の値。
///
/// # 契約
/// - 後: 傾きに `near` からの距離を掛けて `near` の値を足した、演算ごとに丸めた値 @test(sake::guests x3dscene::the_default_host_matches_windows) @test(a_line_starts_at_its_near_value)
///
/// 篩型で絞らない: 整数を受け取らず返さない
pub fn line(near: (Single, Single), far: (Single, Single), at: Single) -> Single {
    (far.1 - near.1) / (far.0 - near.0) * (at - near.0) + near.1
}

impl Opening {
    /// 内側の値 `near` と外側の値 `far` の、向きの位置での値。
    ///
    /// # 契約
    /// - 後: 内側は `near`、外側は `far`、間は差に割合を掛けて `near` を足した、演算ごとに丸めた値 @test(sake::guests x3dscene::the_default_host_matches_windows) @test(a_cone_is_near_inside_and_far_outside)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    pub fn pick(self, near: Single, far: Single) -> Single {
        match self {
            Opening::Inner => near,
            Opening::Outer => far,
            Opening::Between(rate) => (far - near) * rate + near,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_cpu::ieee::Mode;
    use sake_float::{Floats, ONE, Single};

    use super::{line, turned};
    use crate::x3daudio::build::{Build, Opening};

    /// 作りと、その DLL の FPU の環境。
    fn builds() -> impl Strategy<Value = (Build, Floats)> {
        prop_oneof![Just(Build::X87), Just(Build::Sse2)].prop_map(|build| (build, Floats::new(Mode::NEAREST, 0x027F)))
    }

    /// 桁あふれも丸めも起きない大きさの整数値の単精度。
    fn small() -> impl Strategy<Value = f32> {
        (-1000i16..=1000).prop_map(f32::from)
    }

    fn value(floats: Floats, v: f32) -> Single {
        floats.single(v.to_bits())
    }

    proptest! {
        /// 角 0 (余弦 1、正弦 0) では、腕は回らず位置に足されるだけ。
        #[test]
        fn no_turn_leaves_the_arm_where_it_is((build, floats) in builds(), axis in [small(), small(), small()], arm in [small(), small(), small()], at in [small(), small(), small()]) {
            let single = |v: [f32; 3]| v.map(|part| value(floats, part));
            let moved = turned(build, single(axis), (floats.one(), floats.zero()), single(arm), single(at));
            for ((got, side), from) in moved.into_iter().zip(arm).zip(at) {
                prop_assert_eq!(f32::from_bits(got.bits()), side + from);
            }
        }

        /// 直線は、近い方の点の距離では近い方の値。
        #[test]
        fn a_line_starts_at_its_near_value((_, floats) in builds(), x in small(), gap in 1u8..100, from in small(), to in small()) {
            let got = line((value(floats, x), value(floats, from)), (value(floats, x + f32::from(gap)), value(floats, to)), value(floats, x));
            prop_assert_eq!(f32::from_bits(got.bits()), from);
        }

        /// 円錐は、内側で内側の値、外側で外側の値、間の割合 0 と 1 で両端の値。
        #[test]
        fn a_cone_is_near_inside_and_far_outside((_, floats) in builds(), near in small(), far in small()) {
            let (a, b) = (value(floats, near), value(floats, far));
            prop_assert_eq!(Opening::Inner.pick(a, b).bits(), a.bits());
            prop_assert_eq!(Opening::Outer.pick(a, b).bits(), b.bits());
            prop_assert_eq!(f32::from_bits(Opening::Between(floats.zero()).pick(a, b).bits()), near);
            prop_assert_eq!(f32::from_bits(Opening::Between(floats.single(ONE)).pick(a, b).bits()), far);
        }
    }
}
