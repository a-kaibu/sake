//! 射影と視点の性質。点を一つ変換して、射影が約束する場所に写ることを確かめる。

use proptest::prelude::*;

use super::{Depth, Hand, Placed, Span, Viewport, ViewportWords, look_at, parallel_sides, parallel_sized, perspective_fov, perspective_sides, perspective_sized, project, unproject};
use crate::matrix::identity;
use crate::samples::{all_close, config, floats, matrices_close, part, single, singles, values};
use crate::vector::{Route, coord3};

const WITHIN: f32 = 3e-3;

fn hand() -> impl Strategy<Value = Hand> {
    prop_oneof![Just(Hand::Left), Just(Hand::Right)]
}

/// 近い面と遠い面の距離。
fn depth() -> impl Strategy<Value = (f32, f32)> {
    (1u8..=32, 1u8..=64).prop_map(|(near, more)| (f32::from(near) / 4.0, f32::from(near) / 4.0 + f32::from(more)))
}

fn size() -> impl Strategy<Value = f32> {
    (1u8..=64).prop_map(|x| f32::from(x) / 8.0)
}

fn planes((near, far): (f32, f32)) -> Depth {
    Depth { near: single(near), far: single(far) }
}

fn towards(hand: Hand, z: f32) -> f32 {
    match hand {
        Hand::Left => z,
        Hand::Right => -z,
    }
}

proptest! {
    #![proptest_config(config())]

    /// 近い面の隅は画面の隅に、遠い面の点は奥行き 1 に写る。
    #[test]
    fn perspective_sends_the_frustum_to_the_cube(hand in hand(), near_far in depth(), width in size(), height in size()) {
        let (near, far) = near_far;
        let matrix = perspective_sized(floats(), hand, singles([width, height]), planes(near_far));
        let at = |point| values(coord3(singles(point), &matrix, Route::Aligned));
        prop_assert!(all_close(at([width / 2.0, height / 2.0, towards(hand, near)]), [1.0, 1.0, 0.0], WITHIN));
        prop_assert!(all_close(at([0.0, 0.0, towards(hand, far)]), [0.0, 0.0, 1.0], WITHIN));
    }

    /// 原点を中心にした範囲の射影は、幅と高さの射影と同じになる。
    #[test]
    fn centred_sides_equal_sizes(hand in hand(), near_far in depth(), width in size(), height in size()) {
        let spans = [width, height].map(|side| Span { low: single(-side / 2.0), high: single(side / 2.0) });
        let by_size = perspective_sized(floats(), hand, singles([width, height]), planes(near_far));
        prop_assert!(matrices_close(perspective_sides(floats(), hand, spans, planes(near_far)), by_size, WITHIN));
        let flat_by_size = parallel_sized(floats(), hand, singles([width, height]), planes(near_far));
        prop_assert!(matrices_close(parallel_sides(floats(), hand, spans, planes(near_far)), flat_by_size, WITHIN));
    }

    #[test]
    fn parallel_projection_keeps_x_and_y(hand in hand(), near_far in depth(), left in part(), bottom in part(), width in size(), height in size()) {
        let (near, far) = near_far;
        let spans = [(left, width), (bottom, height)].map(|(low, side)| Span { low: single(low), high: single(low + side) });
        let matrix = parallel_sides(floats(), hand, spans, planes(near_far));
        let at = |point| values(coord3(singles(point), &matrix, Route::Aligned));
        prop_assert!(all_close(at([left, bottom, towards(hand, near)]), [-1.0, -1.0, 0.0], WITHIN));
        prop_assert!(all_close(at([left + width, bottom + height, towards(hand, far)]), [1.0, 1.0, 1.0], WITHIN));
    }

    /// 視野の角で決める射影は、近い面の高さと幅で決める射影と同じ縦横の比になる。
    #[test]
    fn field_of_view_keeps_the_aspect(hand in hand(), near_far in depth(), step in 1u8..=40, aspect in size()) {
        let matrix = perspective_fov(floats(), hand, single(f32::from(step) / 16.0), single(aspect), planes(near_far));
        let [x, _, _, _] = values(matrix[0]);
        let [_, y, _, _] = values(matrix[1]);
        prop_assert!(crate::samples::close(x * aspect, y, WITHIN));
    }

    /// 視点は原点に、見る点は正の向き (右手系では負の向き) の z 軸に写る。
    #[test]
    fn look_at_puts_the_target_on_the_z_axis(hand in hand(), eye in prop::array::uniform3(part()), at in prop::array::uniform3(part())) {
        let towards_at: [f32; 3] = std::array::from_fn(|i| at[i] - eye[i]);
        // 上向きと平行に見ると、横の軸が決まらない。
        prop_assume!(towards_at[0].abs() + towards_at[2].abs() > 0.1);
        let view = look_at(floats(), hand, singles(eye), singles(at), singles([0.0, 1.0, 0.0]));
        let map = |point| values(coord3(singles(point), &view, Route::Aligned));
        prop_assert!(all_close(map(eye), [0.0; 3], WITHIN));
        let distance = towards_at.iter().map(|x| x * x).sum::<f32>().sqrt();
        prop_assert!(all_close(map(at), [0.0, 0.0, towards(hand, distance)], WITHIN));
    }

    /// 画面へ射影した点を戻すと、元の点になる。
    #[test]
    fn unproject_undoes_project(near_far in depth(), point in prop::array::uniform3(part()), left in 0u32..64, width in 1u32..2048, height in 1u32..2048) {
        let viewport = Viewport::read(floats(), ViewportWords { left, top: 0, width, height, near: 0, far: 1.0f32.to_bits() });
        let projection = perspective_sized(floats(), Hand::Left, singles([2.0, 2.0]), planes(near_far));
        // 近い面より奥の点。
        let point = [point[0], point[1], near_far.0 + 1.0 + point[2].abs()];
        let placed = |matrix| Some(Placed { matrix, route: Route::Aligned });
        let matrices = [placed(identity(floats())), None, placed(projection)];
        let screen = project(floats(), singles(point), Some(viewport), matrices);
        let Ok(back) = unproject(floats(), screen, Some(viewport), [None, None, placed(projection)]) else {
            return Err(TestCaseError::fail("射影の行列は逆にできる"));
        };
        prop_assert!(all_close(values(back), point, 2e-2), "{:?} != {point:?}", values(back));
    }
}
