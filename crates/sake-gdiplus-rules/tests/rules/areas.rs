//! 切り抜きと、長方形を移す行列。

use proptest::prelude::*;
use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::clip::{Block, bounds_of, placed};
use sake_gdiplus_rules::matrix::Matrix;
use sake_vector::real::Real;

use super::{real, small};

/// 回転の無い、倍率 `scale` と移動 `by` の行列。
fn straight(scale: (i32, i32), by: (i32, i32)) -> Matrix {
    Matrix::of([real(scale.0), Real::ZERO, Real::ZERO, real(scale.1), real(by.0), real(by.1)])
}

fn scale() -> impl Strategy<Value = i32> {
    prop_oneof![-8_i32..0, 1_i32..8]
}

proptest! {
    #[test]
    fn a_placed_rectangle_reads_back(at in (small(), small()), size in (1_i32..64, 1_i32..64), power in 0_i32..4, by in (small(), small())) {
        let times = 1_i32.wrapping_shl(power.unsigned_abs());
        let world = straight((times, times), by);
        let rect = [at.0, at.1, size.0, size.1].map(real);
        let block = placed(rect, &world, Real::ONE);
        prop_assert!(block.is_some_and(|block| !block.is_empty()));
        prop_assert_eq!(bounds_of(block, &world, Real::ONE), Some(rect));
    }

    #[test]
    fn a_turned_world_places_no_block(rect in [small(), small(), small(), small()], slant in 1_i32..8) {
        let world = Matrix::of([Real::ONE, real(slant), Real::ZERO, Real::ONE, Real::ZERO, Real::ZERO]);
        prop_assert_eq!(placed(rect.map(real), &world, Real::ONE), None);
        prop_assert_eq!(bounds_of(Some(Block { left: 0, top: 0, right: 1, bottom: 1 }), &world, Real::ONE), None);
        prop_assert_eq!(Matrix::placed(rect.map(real), &world), None);
        prop_assert_eq!(world.uniform(), None);
    }

    #[test]
    fn a_rectangle_moves_with_its_corners(at in (small(), small()), size in (0_i32..64, 0_i32..64), scale in (scale(), scale()), by in (small(), small())) {
        let world = straight(scale, by);
        let [x, y, width, height] = [at.0, at.1, size.0, size.1].map(real);
        let moved = Matrix::placed([x, y, width, height], &world);
        prop_assert!(moved.is_some());
        let [left, top, across, down] = moved.unwrap_or([Real::ZERO; 4]);
        prop_assert!(Real::ZERO.at_most(across) && Real::ZERO.at_most(down));
        let (one, other) = (world.point(Point { x, y }), world.point(Point { x: x + width, y: y + height }));
        prop_assert!(left.equals(one.x.smaller(other.x)) && (left + across).equals(one.x.larger(other.x)));
        prop_assert!(top.equals(one.y.smaller(other.y)) && (top + down).equals(one.y.larger(other.y)));
    }

    #[test]
    fn a_uniform_scale_keeps_its_ratio(scale in (scale(), scale()), by in (small(), small())) {
        let want = (scale.0 == scale.1 && scale.0 > 0).then(|| (real(scale.0), Point { x: real(by.0), y: real(by.1) }));
        prop_assert_eq!(straight(scale, by).uniform(), want);
    }

    #[test]
    fn a_container_maps_each_step_in_turn(
        scales in [(scale(), scale()), (scale(), scale()), (scale(), scale())], moves in [(small(), small()), (small(), small()), (small(), small())],
        dots in 1_i32..4, at in (small(), small()),
    ) {
        let [mapping, world, base] = [(scales[0], moves[0]), (scales[1], moves[1]), (scales[2], moves[2])].map(|(scale, by)| straight(scale, by));
        let point = Point { x: real(at.0), y: real(at.1) };
        let inner = world.point(mapping.point(point));
        let want = base.point(Point { x: inner.x * real(dots), y: inner.y * real(dots) });
        prop_assert_eq!(mapping.mapped(&world, &base, real(dots)).point(point), want);
    }
}
