//! 回転と四元数の性質。答えの近似の誤りの範囲で、回転が満たすべきことを確かめる。

use proptest::prelude::*;
use sake_float::Angle;

use super::{Stretch, quaternion_axis, quaternion_inverse, quaternion_multiply, quaternion_yaw_pitch_roll, rotation_axis, rotation_quaternion, rotation_x, rotation_y, rotation_z, stretched};
use crate::matrix::{Matrix, identity, multiply, transpose};
use crate::samples::{all_close, config, floats, matrices_close, part, rows, single, singles, values};
use crate::vector::{Route, normalize4, transform2, transform3};

const WITHIN: f32 = 3e-3;

fn angle() -> impl Strategy<Value = f32> {
    (-64i16..=64).prop_map(|step| f32::from(step) / 16.0)
}

fn axis() -> impl Strategy<Value = [f32; 3]> {
    prop::array::uniform3(part()).prop_filter("長さのある軸", |v| v.iter().any(|x| *x != 0.0))
}

fn unit() -> impl Strategy<Value = [f32; 4]> {
    prop::array::uniform4(part()).prop_filter("長さのある四元数", |v| v.iter().any(|x| *x != 0.0)).prop_map(|v| values(normalize4(singles(v))))
}

fn determinant3(m: Matrix) -> f32 {
    let [a, b, c, _] = rows(m);
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
}

/// 転置が逆で、行列式が 1。
fn is_rotation(m: Matrix) -> bool {
    matrices_close(multiply(&m, &transpose(m)), identity(floats()), WITHIN) && (determinant3(m) - 1.0).abs() < WITHIN
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn rotations_are_orthonormal(a in angle(), axis in axis(), q in unit()) {
        prop_assert!(is_rotation(rotation_x(floats(), single(a))));
        prop_assert!(is_rotation(rotation_y(floats(), single(a))));
        prop_assert!(is_rotation(rotation_z(floats(), single(a), Angle::First)));
        prop_assert!(is_rotation(rotation_axis(floats(), singles(axis), single(a))));
        prop_assert!(is_rotation(rotation_quaternion(floats(), singles(q))));
    }

    /// 同じ軸の回転は角を足したものになる。
    #[test]
    fn rotations_about_one_axis_add_their_angles(a in angle(), b in angle()) {
        let sum = single(a + b);
        let (a, b) = (single(a), single(b));
        prop_assert!(matrices_close(multiply(&rotation_x(floats(), a), &rotation_x(floats(), b)), rotation_x(floats(), sum), WITHIN));
        prop_assert!(matrices_close(multiply(&rotation_y(floats(), a), &rotation_y(floats(), b)), rotation_y(floats(), sum), WITHIN));
        let z = |a| rotation_z(floats(), a, Angle::First);
        prop_assert!(matrices_close(multiply(&z(a), &z(b)), z(sum), WITHIN));
    }

    /// 回転は軸を動かさず、軸の回りの行列は座標の軸の行列と同じになる。
    #[test]
    fn the_axis_stays(a in angle(), axis in axis()) {
        let turned = rotation_axis(floats(), singles(axis), single(a));
        let [x, y, z, _] = values(transform3(singles(axis), &turned, Route::Aligned));
        prop_assert!(all_close([x, y, z], axis, WITHIN));
        let along = |v| rotation_axis(floats(), singles(v), single(a));
        prop_assert!(matrices_close(along([1.0, 0.0, 0.0]), rotation_x(floats(), single(a)), WITHIN));
        prop_assert!(matrices_close(along([0.0, 1.0, 0.0]), rotation_y(floats(), single(a)), WITHIN));
        prop_assert!(matrices_close(along([0.0, 0.0, 1.0]), rotation_z(floats(), single(a), Angle::First), WITHIN));
    }

    /// 四元数の積は、一つ目の回転の後に二つ目の回転をしたものになる。
    #[test]
    fn quaternion_products_follow_matrix_products(p in unit(), q in unit()) {
        let matrix = |q| rotation_quaternion(floats(), q);
        let joined = quaternion_multiply(singles(p), singles(q));
        prop_assert!(matrices_close(matrix(joined), multiply(&matrix(singles(p)), &matrix(singles(q))), WITHIN));
    }

    #[test]
    fn a_quaternion_times_its_inverse_is_one(q in unit()) {
        let back = quaternion_inverse(singles(q));
        prop_assert!(all_close(values(quaternion_multiply(singles(q), back)), [0.0, 0.0, 0.0, 1.0], WITHIN));
    }

    /// 軸と角の四元数は軸と角の行列になり、三つの角の四元数は z・x・y の順の回転になる。
    #[test]
    fn quaternions_match_their_matrices(a in angle(), b in angle(), c in angle(), axis in axis()) {
        let by_axis = quaternion_axis(floats(), singles(axis), single(a));
        prop_assert!(matrices_close(rotation_quaternion(floats(), by_axis), rotation_axis(floats(), singles(axis), single(a)), WITHIN));
        let turned = quaternion_yaw_pitch_roll(single(a), single(b), single(c));
        let in_turn = multiply(&multiply(&rotation_z(floats(), single(c), Angle::First), &rotation_x(floats(), single(b))), &rotation_y(floats(), single(a)));
        prop_assert!(matrices_close(rotation_quaternion(floats(), turned), in_turn, WITHIN));
    }

    /// 傾けた軸に沿った点は倍率だけ延び、中心は動かない。
    #[test]
    fn stretching_scales_along_the_leaning_axes(turn in prop_oneof![Just(0.0), angle()], scale in prop::array::uniform2(part()), center in proptest::option::of(prop::array::uniform2(part())), point in prop::array::uniform2(part())) {
        let made = stretched(floats(), &Stretch { center: center.map(singles), angle: single(turn), scale: singles(scale) });
        let [cx, cy] = center.unwrap_or([0.0; 2]);
        // 軸の回転は、試験済みの行列で作る。
        let axes = rotation_z(floats(), single(turn), Angle::First);
        let along = |at: [f32; 2]| values(transform2(singles(at), &axes, Route::Aligned));
        let [px, py, ..] = along([point[0], point[1]]);
        let [sx, sy, ..] = along([point[0] * scale[0], point[1] * scale[1]]);
        let [x, y, z, w] = values(transform2(singles([cx + px, cy + py]), &made, Route::Aligned));
        prop_assert!(all_close([x, y, z, w], [cx + sx, cy + sy, 0.0, 1.0], 2e-2), "{x} {y} {z} {w}");
        prop_assert!(matrices_close(transpose(transpose(made)), made, 0.0) && rows(made)[2] == [0.0, 0.0, 1.0, 0.0]);
    }
}
