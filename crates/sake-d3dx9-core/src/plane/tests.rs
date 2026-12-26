//! 平面の性質。

use proptest::prelude::*;

use super::{from_point_normal, from_points, intersect_line, left_lanes, normalize, saturate};
use crate::samples::{all_close, config, floats, part, single, singles, small, value, values};

/// 平面の式に点を入れた値。
fn side(plane: [f32; 4], point: [f32; 3]) -> f32 {
    plane[0] * point[0] + plane[1] * point[1] + plane[2] * point[2] + plane[3]
}

fn point() -> impl Strategy<Value = [f32; 3]> {
    prop::array::uniform3(small()).prop_map(|p| p.map(f32::from))
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn the_point_lies_on_the_plane(at in point(), normal in point()) {
        let plane = values(from_point_normal(singles(at), singles(normal)));
        prop_assert_eq!([plane[0], plane[1], plane[2]], normal);
        prop_assert!(side(plane, at) == 0.0);
    }

    /// 一直線に並ぶ三点は平面を決めない (実機も辺を長さ 1 にしてから外積を取るので、答えは丸めの残りになる)。
    #[test]
    fn three_points_lie_on_their_plane(a in point(), b in point(), c in point()) {
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|i| b[i] - a[i]), std::array::from_fn(|i| c[i] - a[i]));
        prop_assume!([(0, 1), (1, 2), (2, 0)].iter().any(|&(i, j)| u[i] * v[j] - u[j] * v[i] != 0.0));
        let plane = values(from_points(singles(a), singles(b), singles(c)));
        let size = plane[..3].iter().map(|x| x * x).sum::<f32>().sqrt();
        prop_assert!((size - 1.0).abs() < 1e-3, "{size}");
        for at in [a, b, c] {
            prop_assert!(side(plane, at).abs() < 0.5, "{plane:?} {at:?}");
        }
    }

    #[test]
    fn normalizing_keeps_the_plane(at in point(), normal in point()) {
        prop_assume!(normal != [0.0; 3]);
        let plane = values(from_point_normal(singles(at), singles(normal)));
        let unit = values(normalize(floats(), singles(plane)));
        let size = plane[..3].iter().map(|x| x * x).sum::<f32>().sqrt();
        for (u, p) in unit.into_iter().zip(plane) {
            prop_assert!((u * size - p).abs() <= (p.abs() + 1.0) * 1e-3);
        }
    }

    /// 交点は平面の上にあり、二点を通る直線の上にある。平行な直線は答えを持たない。
    #[test]
    fn the_crossing_lies_on_the_plane(normal in point(), d in small(), from in point(), to in point()) {
        let plane = [normal[0], normal[1], normal[2], f32::from(d)];
        let slope = side(plane, to) - side(plane, from);
        match intersect_line(singles(plane), singles(from), singles(to)) {
            Ok(at) => {
                prop_assert!(slope != 0.0);
                let at = values(at);
                let size = 1.0 + at.iter().map(|x| x.abs()).sum::<f32>();
                prop_assert!(side(plane, at).abs() <= size * 0.1, "{at:?}");
                let along: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
                let away: [f32; 3] = std::array::from_fn(|i| at[i] - from[i]);
                for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                    prop_assert!((along[i] * away[j] - along[j] * away[i]).abs() <= size * 0.5);
                }
            }
            Err(_) => prop_assert!(slope == 0.0),
        }
        prop_assert_eq!(value(crate::samples::single(0.0)), 0.0);
    }

    /// 彩度は、明るさの重みで作った灰色 (0) と元の色 (1) の間を一直線に進み、不透明度は変えない。
    #[test]
    fn saturation_moves_between_grey_and_the_colour(color in prop::array::uniform4(part()), rate in part()) {
        let [red, green, blue, alpha] = color;
        let grey = red * 0.2125 + green * 0.7154 + blue * 0.0721;
        let answer = values(saturate(singles(color), single(rate)));
        let expected = [red, green, blue].map(|part| grey + rate * (part - grey));
        prop_assert!(all_close(answer, [expected[0], expected[1], expected[2], alpha], 1e-5), "{answer:?}");
    }

    /// 残った欄の足し算は、一つでもシグナルを出す NaN か非正規化数があれば、その旗だけを残す。
    #[test]
    fn left_lanes_raise_what_adding_zero_raises(lanes in prop::array::uniform4(prop_oneof![Just(0u32), Just(0x3F80_0000), Just(0x7F80_0000), Just(0x7FC0_0000), Just(0x7F80_0001), Just(1), any::<u32>()])) {
        let class = |bits: u32| (bits >> 23 & 0xFF, bits & 0x7F_FFFF);
        let invalid = lanes.iter().any(|bits| matches!(class(*bits), (0xFF, 1..=0x3F_FFFF)));
        let denormal = lanes.iter().any(|bits| matches!(class(*bits), (0, 1..)));
        let (sse, x87) = left_lanes(floats().singles(lanes)).registers();
        prop_assert_eq!((sse.bits(), x87), (u16::from(invalid) | u16::from(denormal) << 1, 0));
    }
}
