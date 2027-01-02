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
    let far = dx.saturating_abs().saturating_add(dy.saturating_abs());
    far < 256 || (far == 256 && (dy > 0 || (dy == 0 && dx > 0 && upright)))
}

proptest::proptest! {
    #[test]
    fn axis_lines_leave_their_diamonds(start in 0i64..2048, end in 0i64..2048, side in 0i64..2048, upright: bool, flipped: bool, coarse: bool) {
        // 境目にちょうど乗る線を多く出す。
        let side = if coarse { side & !63 } else { side };
        let point = |at: i64| if upright { spot(side, at) } else { spot(at, side) };
        // 窓の座標は 1/256 画素の最も近い所へ寄る。
        let near = |at: i64| (crate::number::real(at) + 0.25) / 256.0;
        let ([a, b], [c, d]) = if upright { ([side, start], [side, end]) } else { ([start, side], [end, side]) };
        proptest::prop_assert_eq!([snapped([near(a), near(b)]), snapped([near(c), near(d)])], [point(start), point(end)]);
        let Some(stroke) = Stroke::on_axis(point(start), point(end), flipped) else {
            proptest::prop_assert_eq!(start, end);
            return Ok(());
        };
        let mut got: Vec<(i64, i64)> = stroke.steps(-2..12).map(|at| stroke.run(at)).map(|run| {
            assert_eq!(run.end, run.first.saturating_add(1));
            if upright { (run.first, run.at) } else { (run.at, run.first) }
        }).collect();
        got.sort_unstable();
        let lies = |x: i64, y: i64, at: i64| {
            let held = point(0);
            let (px, py) = if upright { (held.x.0.saturating_mul(2), at) } else { (at, held.y.0.saturating_mul(2)) };
            let middle = |cell: i64| cell.saturating_mul(512).saturating_add(256);
            let dy = py.saturating_sub(middle(y));
            in_diamond((px.saturating_sub(middle(x)), if flipped { dy.saturating_neg() } else { dy }), upright)
        };
        let [low, high] = [start.min(end), start.max(end)].map(|at| at.saturating_mul(2));
        let mut want = Vec::new();
        for x in -2..12 {
            for y in -2..12 {
                if (low..=high).any(|at| lies(x, y, at)) && !lies(x, y, end.saturating_mul(2)) {
                    want.push((x, y));
                }
            }
        }
        proptest::prop_assert_eq!(got, want);
    }
}

/// 画素 (`x`, `y`) の菱形の決まりを、線分の上の折れる点を全て調べて確かめる (Direct3D の向き、1/256 画素)。
fn covers([x0, y0]: [i64; 2], [x1, y1]: [i64; 2], [x, y]: [i64; 2]) -> bool {
    let (dx, dy) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    let (cx, cy) = (x.saturating_mul(256).saturating_add(128), y.saturating_mul(256).saturating_add(128));
    // 線分の上の、割合 `of / by` の点の中心からの縦と横の長さの和が半画素より小さいか。
    let near = |of: i64, by: i64| {
        let (of, by) = if by < 0 { (of.saturating_neg(), by.saturating_neg()) } else { (of, by) };
        let far = |from: i64, step: i64, center: i64| from.saturating_sub(center).saturating_mul(by).saturating_add(step.saturating_mul(of)).saturating_abs();
        (0..=by).contains(&of) && far(x0, dx, cx).saturating_add(far(y0, dy, cy)) < by.saturating_mul(128)
    };
    let across = dx.saturating_abs() >= dy.saturating_abs();
    if !near(1, 1) {
        return near(0, 1) || near(cx.saturating_sub(x0), dx) || near(cy.saturating_sub(y0), dy);
    }
    // 短い向きの中心を横切る所。
    let (of, by, off) = if across {
        let of = cy.saturating_sub(y0);
        (of, dy, x0.saturating_sub(cx).saturating_mul(dy).saturating_add(dx.saturating_mul(of)).saturating_mul(dx.signum()))
    } else {
        let of = cx.saturating_sub(x0);
        (of, dx, y0.saturating_sub(cy).saturating_mul(dx).saturating_add(dy.saturating_mul(of)).saturating_mul(dy.signum()))
    };
    let off = off.saturating_mul(by.signum());
    off < 0 && off > by.saturating_abs().saturating_mul(-128) && of.saturating_mul(by.signum()) >= 0
}

proptest::proptest! {
    #[test]
    fn slanted_lines_leave_their_diamonds(from in proptest::array::uniform2(0i64..2048), to in proptest::array::uniform2(0i64..2048), flipped: bool) {
        let [[x0, y0], [x1, y1]] = [from, to];
        let Some(stroke) = Stroke::slanted(spot(x0, y0), spot(x1, y1), flipped) else { return Ok(()) };
        let mut got: Vec<[i64; 2]> = stroke.steps(-8..16).map(|at| stroke.run(at)).map(|run| {
            assert_eq!(run.end, run.first.saturating_add(1));
            if stroke.upright { [run.first, run.at] } else { [run.at, run.first] }
        }).collect();
        got.sort_unstable();
        let turned = |[x, y]: [i64; 2]| [x, if flipped { y.saturating_neg() } else { y }];
        let row = |y: i64| if flipped { y.saturating_neg().saturating_sub(1) } else { y };
        let mut want = Vec::new();
        for x in -2..10 {
            for y in -2..10 {
                if covers(turned(from), turned(to), [x, row(y)]) {
                    want.push([x, y]);
                }
            }
        }
        proptest::prop_assert_eq!(got, want);
    }
}
