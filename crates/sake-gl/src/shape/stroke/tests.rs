//! 決まった入力と性質で確かめる。

use crate::shape::stroke::Along;
use super::{GdiLine, Run, Stroke, Width, snapped, stippled};
use crate::format::Depth;
use crate::shape::grid::{Spot, Sub};

fn spot(x: i64, y: i64) -> Spot {
    Spot { x: Sub(x), y: Sub(y) }
}

fn runs(from: Spot, to: Spot, width: Width) -> Vec<Run> {
    let stroke = Stroke::new(from, to, width).unwrap();
    stroke.steps(0..8).map(|at| stroke.run(at)).collect()
}

#[test]
fn lines_start_at_their_diamond() {
    // 中心から中心へは、初めの画素を描き、終わりの画素を描かない。
    let level = runs(spot(128, 128), spot(900, 128), Width::Pixels(1));
    assert_eq!(level, [0, 1, 2].map(|at| Run { at, first: 0, end: 1 }));
    let back = runs(spot(896, 128), spot(128, 128), Width::Pixels(1));
    assert_eq!(back.iter().map(|run| run.at).collect::<Vec<_>>(), [3, 2, 1]);
    // 菱形の外の端は、次の中心から。
    assert_eq!(runs(spot(250, 250), spot(1000, 250), Width::Pixels(1)).iter().map(|run| run.at).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(runs(spot(-5000, 128), spot(5000, 128), Width::Pixels(1)).len(), 8);
    assert!(Stroke::new(spot(1, 1), spot(1, 1), Width::Pair).is_none());
    assert!(Stroke::new(spot(0, 0), spot(256, 256), Width::Pair).unwrap().upright);
}

#[test]
fn wide_lines_cover_their_width() {
    assert!(!Stroke::new(spot(0, 0), spot(256, 256), Width::Pixels(2)).unwrap().upright);
    let first = |width, upright| {
        let (from, to) = if upright { (spot(512, 128), spot(512, 900)) } else { (spot(128, 512), spot(900, 512)) };
        let run = *runs(from, to, width).first().unwrap();
        (run.first, run.end)
    };
    // 境目のちょうど上は、横長なら下、縦長なら右。
    assert_eq!([first(Width::Pixels(1), false), first(Width::Pixels(1), true)], [(1, 2), (2, 3)]);
    assert_eq!([first(Width::Pixels(2), false), first(Width::Pixels(3), true)], [(1, 3), (1, 4)]);
    assert_eq!([first(Width::Pair, false), first(Width::Pair, true)], [(1, 3), (2, 4)]);
    assert_eq!([first(Width::Entering(3, Sub(513)), true), first(Width::Entering(3, Sub(511)), false)], [(2, 5), (-1, 2)]);
}

#[test]
fn colors_and_depths_follow_the_line() {
    let stroke = Stroke::new(spot(128, 128), spot(1152, 128), Width::Pixels(1)).unwrap();
    assert_eq!(stroke.color([[0.0; 4], [1.0; 4]], Along { from: 0, at: 2 }), [0.5; 4]);
    assert_eq!((stroke.depth([0.0, 1.0], Along { from: 0, at: 2 }, Depth::Bits32), stroke.depth([0.5, 0.5], Along { from: 0, at: 2 }, Depth::Bits16)), (1 << 31, 0x7ffe));
    let back = Stroke::new(spot(1152, 128), spot(128, 128), Width::Pixels(1)).unwrap();
    assert_eq!((back.depth([0.0, 1.0], Along { from: 4, at: 3 }, Depth::Bits32), back.color([[0.0; 4], [1.0; 4]], Along { from: 4, at: 3 })), (1 << 30, [0.25; 4]));
}

#[test]
fn patterns_repeat() {
    assert_eq!([0, 1, 2, 3, 32].map(|count| stippled(1, 2, count)), [true, true, false, false, true]);
}

#[test]
fn gdi_lines_step_as_line_to() {
    let line = |from: [f64; 2], to: [f64; 2]| {
        let line = GdiLine::new([from, to], [[0.0; 2]; 2]);
        (0..line.length()).map(|at| line.pixel(at)).collect::<Vec<_>>()
    };
    assert_eq!(line([0.5, 0.5], [4.5, 2.5]), [[0, 0], [1, 0], [2, 1], [3, 1]]);
    assert_eq!(line([0.5, 2.5], [4.5, 0.5]), [[0, 2], [1, 1], [2, 1], [3, 0]]);
    assert!(line([1.5, 1.5], [1.5, 1.5]).is_empty());
    // 1/16 のちょうど半分は、割った座標が半分以上なら小さい方。
    assert_eq!([0.0, 0.5].map(|flat| super::device(1.5 - 1.0 / 32.0, flat)), [1, 0]);
}

/// Direct3D の向きで見た、点 (`dx`, `dy`) が画素の中心の菱形の中か (座標は 1/512 画素)。
fn in_diamond((dx, dy): (i64, i64), upright: bool) -> bool {
    let far = dx.abs() + dy.abs();
    far < 256 || (far == 256 && (dy > 0 || (dy == 0 && dx > 0 && upright)))
}

proptest::proptest! {
    #[test]
    fn axis_lines_leave_their_diamonds(start in 0i64..2048, end in 0i64..2048, side in 0i64..2048, upright: bool, flipped: bool, coarse: bool) {
        // 境目にちょうど乗る線を多く出す。
        let side = if coarse { side / 64 * 64 } else { side };
        let point = |at: i64| if upright { spot(side, at) } else { spot(at, side) };
        // 窓の座標は 1/256 画素の最も近い所へ寄る。
        let near = |at: i64| (at as f64 + 0.25) / 256.0;
        proptest::prop_assert_eq!(snapped([near(start), near(end)]), spot(start, end));
        let Some(stroke) = Stroke::on_axis(point(start), point(end), flipped) else {
            proptest::prop_assert_eq!(start, end);
            return Ok(());
        };
        let mut got: Vec<(i64, i64)> = stroke.steps(-2..12).map(|at| stroke.run(at)).map(|run| {
            assert_eq!(run.end, run.first + 1);
            if upright { (run.first, run.at) } else { (run.at, run.first) }
        }).collect();
        got.sort_unstable();
        let lies = |x: i64, y: i64, at: i64| {
            let p = point(0);
            let (px, py) = if upright { (p.x.0 * 2, at) } else { (at, p.y.0 * 2) };
            let dy = py - (y * 512 + 256);
            in_diamond((px - (x * 512 + 256), if flipped { -dy } else { dy }), upright)
        };
        let mut want = Vec::new();
        for x in -2..12 {
            for y in -2..12 {
                if (start.min(end) * 2..=start.max(end) * 2).any(|at| lies(x, y, at)) && !lies(x, y, end * 2) {
                    want.push((x, y));
                }
            }
        }
        proptest::prop_assert_eq!(got, want);
    }
}
