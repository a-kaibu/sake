//! 走査変換を、標本の真ん中ごとに内か外かを決める素朴な計算と比べる。

use super::{At, Point, Scan, Span, Units, bare, center};
use proptest::prelude::*;
use std::num::Wrapping;

/// 曲線の上の点。
const fn on(x: i64, y: i64) -> Point {
    Point { x, y, on: true }
}

/// 細い所の標本を補うか。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dropout {
    /// 補わない。
    Off,
    /// 補う。
    On,
}

/// 輪郭 `contours` の灯った標本 (列, 行) を小さい順に、重なりを除いて。
fn lit(contours: &[Vec<Point>], dropout: Dropout) -> Vec<(i64, i64)> {
    let mut scan = Scan::default();
    for contour in contours {
        scan.contour(contour).unwrap();
    }
    let rows: Vec<(i64, Vec<Span>)> = match dropout {
        Dropout::Off => bare(&scan.rows.pairs().unwrap()).into_iter().collect(),
        Dropout::On => scan.spans().unwrap(),
    };
    let mut cells: Vec<(i64, i64)> = rows.iter().flat_map(|(row, spans)| spans.iter().flat_map(move |(start, end)| (*start..*end).map(move |column| (column, *row)))).collect();
    cells.sort_unstable();
    cells.dedup();
    cells
}

/// 辺 `from` → `to` に対する点 `at` の側 (右が正)。
fn right_of(from: At, to: At, at: At) -> Units {
    (at.0 - from.0) * (to.1 - from.1) - (at.1 - from.1) * (to.0 - from.0)
}

/// 頂点の座標: 標本の真ん中を通らない値 (頂点が真ん中に乗る規則は字の画素で確かめる)。
fn coordinate() -> impl Strategy<Value = Units> {
    (-640i64..640).prop_filter("標本の真ん中を通る", |value| value.rem_euclid(64) != 32).prop_map(Wrapping)
}

/// 三つの頂点。
fn corners() -> impl Strategy<Value = [At; 3]> {
    [(coordinate(), coordinate()), (coordinate(), coordinate()), (coordinate(), coordinate())]
}

proptest! {
    /// 右回りの三角形の灯りが、真ん中が内か辺の上の標本の全てであること。
    #[test]
    fn straight_edges_light_the_centers_on_both_sides(corners in corners()) {
        let [a, b, c] = corners;
        let none = Wrapping(0);
        let (b, c) = if right_of(a, b, c) < none { (c, b) } else { (b, c) };
        prop_assume!(right_of(a, b, c) != none);
        let inside = |at: At| right_of(a, b, at) >= none && right_of(b, c, at) >= none && right_of(c, a, at) >= none;
        let want: Vec<(i64, i64)> = (-11..11).flat_map(|column| (-11..11).map(move |row| (column, row))).filter(|(column, row)| inside((center(*column), center(*row)))).collect();
        prop_assert_eq!(lit(&[vec![on(a.0.0, a.1.0), on(b.0.0, b.1.0), on(c.0.0, c.1.0)]], Dropout::Off), want);
    }

    /// 二次曲線と弦の間の灯りが、弦の内側で、真ん中から曲線までの横か縦の隔たりが 1/64 標本を超える所では、細かく分けた曲線の内外と同じこと。
    #[test]
    fn curves_stay_near_the_exact_parabola(corners in corners()) {
        let [from, control, to] = corners;
        prop_assume!(right_of(from, control, to) > Wrapping(0));
        let cells = lit(&[vec![on(from.0.0, from.1.0), Point { x: control.0.0, y: control.1.0, on: false }, on(to.0.0, to.1.0)]], Dropout::Off);
        // 陰関数: 重心座標 (u, v, w) で v² < 4 u w なら曲線の内側。どれも三角形の面積の倍数。
        let inside = |at: At| {
            let (u, v, w) = (right_of(control, to, at), right_of(to, from, at), right_of(from, control, at));
            let none = Wrapping(0);
            v >= none && u >= none && w >= none && v * v <= Wrapping(4) * u * w
        };
        for column in -11..11 {
            for row in -11..11 {
                let at = (center(column), center(row));
                let around = [(-2, 0), (2, 0), (0, -2), (0, 2)].map(|(x, y)| inside((at.0 + Wrapping(x), at.1 + Wrapping(y))));
                if around.iter().all(|same| *same == around[0]) && inside(at) == around[0] {
                    prop_assert_eq!(cells.contains(&(column, row)), around[0], "列 {} 行 {}", column, row);
                }
            }
        }
    }
}

/// 標本の真ん中の間の細い縦の線は、上下の端を除いて左の標本が灯り、補わなければ何も灯らないこと。
#[test]
fn a_thin_stroke_keeps_a_sample() {
    let bar = vec![on(40, 0), on(40, 640), on(50, 640), on(50, 0)];
    assert_eq!(lit(std::slice::from_ref(&bar), Dropout::Off), []);
    assert_eq!(lit(&[bar], Dropout::On), (1..9).map(|row| (0, row)).collect::<Vec<_>>());
}

/// 同じ列で縦に隣り合う二つの細い横の線は、上の線だけが標本を持つこと (上から順に見て、足した標本も灯りに数える)。
#[test]
fn the_upper_of_two_thin_strokes_is_kept() {
    let stroke = |y: i64| vec![on(0, y), on(0, y + 10), on(640, y + 10), on(640, y)];
    assert_eq!(lit(&[stroke(40)], Dropout::On), (1..9).map(|column| (column, 0)).collect::<Vec<_>>());
    assert_eq!(lit(&[stroke(40), stroke(104)], Dropout::On), (1..9).map(|column| (column, 1)).collect::<Vec<_>>());
}
