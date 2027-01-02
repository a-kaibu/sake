//! 多角形を塗る表を、点を一つずつ巻き数で調べた答えと照らす。

use sake_geom::FillRule;
use sake_geom::Point;
use proptest::prelude::*;

use super::{Area, Mask, Sampling, level};
use crate::flat::Mark;

/// 範囲の一方の向きの画素の数。
const SIDE: u32 = 5;

/// 点 (`x`, `y`) の左を通る縁の、向きごとの数の和。点は縁の格子の `scale` 分の一で数え、縁の上の端は含み、下の端は含まない。
fn turns(polygons: &[Vec<Mark>], [x, y]: [i64; 2], scale: i64) -> i64 {
    polygons.iter().flat_map(|points| points.iter().zip(points.iter().cycle().skip(1))).map(|(from, to)| {
        let ([a, b], [c, d]) = (from.map(|at| i64::from(at).strict_mul(scale)), to.map(|at| i64::from(at).strict_mul(scale)));
        let side = x.strict_sub(a).strict_mul(d.strict_sub(b)).strict_sub(y.strict_sub(b).strict_mul(c.strict_sub(a)));
        i64::from(b <= y && y < d && side >= 0).strict_sub(i64::from(d <= y && y < b && side <= 0))
    }).sum()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn masks_match_a_count_of_every_sample(
        polygons in prop::collection::vec(prop::collection::vec([-20..100_i32, -20..100_i32], 1..7), 1..3),
        rule in prop::sample::select(&FillRule::EACH),
        kind in 0..3_usize,
    ) {
        let (sampling, samples, grid) = [(Sampling::Smooth, 8, 16), (Sampling::Whole, 1, 16), (Sampling::Fine, 1, 256)][kind];
        let polygons: Vec<Vec<Mark>> = polygons.into_iter().map(|points| points.into_iter().map(|point| point.map(|at| at.strict_mul(grid / 16))).collect()).collect();
        let mask = Mask::new(&polygons, rule, sampling, Area { left: 0, top: 0, right: SIDE, bottom: SIDE });
        for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
            let points = (0..samples).flat_map(|down| (0..samples).map(move |across| [i64::from(x).strict_mul(samples).strict_add(across), i64::from(y).strict_mul(samples).strict_add(down)]));
            let inside = points.filter(|point| {
                let turns = turns(&polygons, point.map(|at| at.strict_mul(i64::from(grid))), samples);
                match rule {
                    FillRule::Winding => turns != 0,
                    FillRule::Alternate => turns % 2 != 0,
                }
            }).count();
            prop_assert_eq!(mask.level(Point { x, y }), level(u32::try_from(inside).unwrap().strict_mul(if samples == 8 { 1 } else { 64 })));
        }
    }
}
