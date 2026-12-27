use super::{Facing, OutlinePoint, Spot, Stroke, figure};

/// 直線で戻る輪郭は戻る線を渡さず、制御点から始まる輪郭は終わりの点から始まる。二つ続く制御点は中点を通る。
#[test]
fn a_contour_becomes_lines_and_curves() {
    let spot = Spot { scale: 1.0, origin: [0.0, 0.0], turned: None, oblique: false };
    let point = |(x, y, on)| OutlinePoint { x, y, on };
    let drawn = |points: &[(i16, i16, bool)]| {
        let mut strokes = Vec::new();
        figure(&points.iter().copied().map(point).collect::<Vec<_>>(), spot, &mut strokes).map(|()| strokes)
    };
    let at = |x: f32, y: f32| [x.to_bits(), y.to_bits()];
    assert_eq!(drawn(&[(1, 0, true), (3, 0, true), (3, 2, true)]), Some(vec![Stroke::Begin(at(1.0, 0.0)), Stroke::Line(at(3.0, 0.0)), Stroke::Line(at(3.0, -2.0)), Stroke::End]));
    let round = drawn(&[(0, 4, false), (4, 4, false), (4, 0, true)]).unwrap_or_default();
    assert_eq!(round.first(), Some(&Stroke::Begin(at(4.0, 0.0))));
    assert_eq!(round.iter().filter_map(|stroke| if let Stroke::Curve([_, _, to]) = stroke { Some(*to) } else { None }).collect::<Vec<_>>(), [at(2.0, -4.0), at(4.0, 0.0)]);
    assert_eq!(drawn(&[(0, 4, false), (4, 4, false)]), None);
    assert_eq!(drawn(&[]), Some(Vec::new()));
}

use super::Pen;
use proptest::prelude::*;
use sake_font::design::Extent;

/// 任意の輪郭。
fn any_contour() -> impl Strategy<Value = Vec<OutlinePoint>> {
    proptest::collection::vec((-2000..2000_i16, -2000..2000_i16, any::<bool>()).prop_map(|(x, y, on)| OutlinePoint { x, y, on }), 0..12)
}

proptest! {
    /// 点の無い輪郭は何も足さず、両端が制御点の輪郭は拒み、他は始めと閉じる呼び出しが一度ずつで、間は線と曲線だけ。呼び出しは点より多くない。
    #[test]
    fn every_contour_is_one_closed_figure(contour in any_contour()) {
        let mut strokes = vec![Stroke::Fill];
        let made = figure(&contour, Spot { scale: 0.5, origin: [3.0, 4.0], turned: None, oblique: false }, &mut strokes);
        let loose = contour.first().zip(contour.last()).is_some_and(|(first, last)| !first.on && !last.on);
        prop_assert_eq!(made.is_none(), loose);
        if made.is_some() && !contour.is_empty() {
            let inner = strokes.get(2..strokes.len().strict_sub(1)).unwrap_or_default();
            prop_assert!(matches!(strokes.get(1), Some(Stroke::Begin(_))));
            prop_assert_eq!(strokes.last(), Some(&Stroke::End));
            prop_assert!(inner.iter().all(|stroke| matches!(stroke, Stroke::Line(_) | Stroke::Curve(_))));
            prop_assert!(inner.len() <= contour.len());
        } else {
            prop_assert_eq!(strokes.len(), 1);
        }
    }

    /// 送りを与えなければ字の送り (横に寝かせれば縦の送り) だけ進み、右から左は左から右の逆へ進む。
    #[test]
    fn the_pen_moves_by_the_advance(width in 0..3000_u16, height in 0..3000_u16, advance in proptest::option::of(0..500_i16), sideways: bool, leftward: bool) {
        let extent = Extent { bounds: [0, 0, 0, 0], width, height, top: 0 };
        let mut pen = Pen { scale: 1.0, at: 0.0, sideways, leftward };
        let spot = pen.spot(extent, advance.map(f32::from), [0.0, 0.0]);
        let natural = f32::from(if sideways { height } else { width });
        let step = advance.map_or(natural, f32::from);
        let [left, _] = spot.origin;
        prop_assert_eq!(pen.at.to_bits(), (if leftward { 0.0 - step } else { 0.0 + step }).to_bits());
        prop_assert_eq!(left.to_bits(), (if leftward { 0.0 - natural } else { 0.0_f32 }).to_bits());
        prop_assert_eq!(spot.turned.is_some(), sideways);
    }

    #[test]
    fn a_new_pen_scales_units_to_the_size(size in 0_u16..1000, unit in 1_u16..4096, sideways: bool, leftward: bool) {
        let pen = Pen::new(f32::from(size), unit, Facing { sideways, leftward });
        prop_assert_eq!(pen.scale.to_bits(), (f32::from(size) / f32::from(unit)).to_bits());
        prop_assert_eq!((pen.at.to_bits(), pen.sideways, pen.leftward), (0, sideways, leftward));
    }
}
