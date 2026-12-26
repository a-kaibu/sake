//! ベクトルの性質。

use proptest::prelude::*;

use super::{Route, bulk, coord2, coord3, normal2, normal3, normalize2, normalize3, normalize4, transform2, transform3, transform4};
use crate::samples::{all_close, config, floats, matrix, single, singles, small, value, values};

type Whole = [[i16; 4]; 4];

fn whole() -> impl Strategy<Value = Whole> {
    prop::array::uniform4(prop::array::uniform4(small()))
}

fn route() -> impl Strategy<Value = Route> {
    prop_oneof![Just(Route::Aligned), Just(Route::Unaligned)]
}

/// 行ベクトルと行列の積。
fn dot(point: [i16; 4], rows: Whole) -> [f32; 4] {
    std::array::from_fn(|column| (0..4).map(|k| f32::from(point[k]) * f32::from(rows[k][column])).sum())
}

fn length<const N: usize>(vector: [f32; N]) -> f32 {
    vector.iter().map(|x| x * x).sum::<f32>().sqrt()
}

proptest! {
    #![proptest_config(config())]

    /// どの順の式でも、丸めの起きない入力では行列との積になる。
    #[test]
    fn transforms_are_the_row_vector_product(point in prop::array::uniform4(small()), rows in whole(), route in route()) {
        let at = point.map(|x| single(f32::from(x)));
        let matrix = matrix(rows);
        let [x, y, z, w] = point;
        prop_assert_eq!(values(transform4(at, &matrix, route)), dot([x, y, z, w], rows));
        prop_assert_eq!(values(transform3([at[0], at[1], at[2]], &matrix, route)), dot([x, y, z, 1], rows));
        prop_assert_eq!(values(transform2([at[0], at[1]], &matrix, route)), dot([x, y, 0, 1], rows));
        let turned = dot([x, y, z, 0], rows);
        prop_assert_eq!(values(normal3([at[0], at[1], at[2]], &matrix, route)), [turned[0], turned[1], turned[2]]);
    }

    #[test]
    fn coordinates_are_divided_by_w(point in prop::array::uniform3(small()), rows in whole(), route in route()) {
        let [x, y, z] = point;
        let [tx, ty, tz, w] = dot([x, y, z, 1], rows);
        prop_assume!(w != 0.0);
        let answer = values(coord3(point.map(|x| single(f32::from(x))), &matrix(rows), route));
        prop_assert!(all_close(answer, [tx / w, ty / w, tz / w], 1e-4), "{answer:?}");
    }

    /// 二成分の点と向きは、奥行きが 0 の三成分と同じ所へ、どの順の式でも移る。
    #[test]
    fn flat_points_move_like_deep_ones(point in prop::array::uniform2(small()), rows in whole(), route in prop_oneof![route(), Just(Route::Bulk)]) {
        let [x, y] = point;
        let [tx, ty, _, w] = dot([x, y, 0, 1], rows);
        let (at, moving) = (point.map(|x| single(f32::from(x))), matrix(rows));
        if w != 0.0 {
            let answer = values(coord2(at, &moving, route));
            prop_assert!(all_close(answer, [tx / w, ty / w], 1e-4), "{answer:?}");
        }
        let [tx, ty, _, _] = dot([x, y, 0, 0], rows);
        prop_assert_eq!(values(normal2(at, &moving, route)), [tx, ty]);
    }

    /// 長さを 1 にしても向きは変わらない。
    #[test]
    fn normalized_vectors_have_length_one(v in prop::array::uniform4(-1000i16..=1000)) {
        let v = v.map(f32::from);
        let check = |answer: &[f32], of: &[f32]| -> Result<(), TestCaseError> {
            let (size, was) = (answer.iter().map(|x| x * x).sum::<f32>().sqrt(), of.iter().map(|x| x * x).sum::<f32>().sqrt());
            if was == 0.0 {
                prop_assert!(answer.iter().all(|x| *x == 0.0));
                return Ok(());
            }
            prop_assert!((size - 1.0).abs() < 1e-3, "長さ {size}");
            for (a, o) in answer.iter().zip(of) {
                prop_assert!((a * was - o).abs() <= was * 1e-3);
            }
            Ok(())
        };
        check(&values(normalize2(floats(), singles([v[0], v[1]]))), &v[..2])?;
        check(&values(normalize3(floats(), singles([v[0], v[1], v[2]]))), &v[..3])?;
        if length(v) != 0.0 {
            check(&values(normalize4(singles(v))), &v)?;
        }
    }

    /// 長さの二乗が 2^-46 より小さいベクトルは 0 になる。
    #[test]
    fn tiny_vectors_become_zero(v in prop::array::uniform3(-16i16..=16)) {
        let v = v.map(|x| f32::from(x) * f32::from_bits(0x3200_0000));
        let answer = values(normalize3(floats(), singles(v)));
        if v.iter().map(|x| x * x).sum::<f32>() < f32::from_bits(0x2880_0000) {
            prop_assert_eq!(answer, [0.0; 3]);
        } else {
            prop_assert!((length(answer) - 1.0).abs() < 1e-3);
        }
    }

    /// まとめて計算する個数は四の倍数で、11 個より少なければ無く、残りは四つより少ない。
    #[test]
    fn bulk_counts_whole_groups_of_four(count in prop_oneof![0u32..64, any::<u32>()]) {
        let together = bulk(count);
        prop_assert!(together.is_multiple_of(4) && together <= count);
        prop_assert_eq!(together == 0, count < 11);
        prop_assert!(together == 0 || count.saturating_sub(together) < 4);
        prop_assert_eq!(value(single(0.0)), 0.0);
    }
}
