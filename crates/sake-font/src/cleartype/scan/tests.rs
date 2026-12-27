//! 走査変換: 決まった例と、任意の三角形・二次曲線での性質。

use super::{At, Dropout, Lines, Midpoint, Point, Scan, Vertices, Walk, center};
use proptest::prelude::*;
use std::num::Wrapping;

/// 位置。
fn at(x: i64, y: i64) -> At {
    (Wrapping(x), Wrapping(y))
}

/// 交わりの (番号, 交わる番号) の並び (灯り始めと灯り終えを分けない)。
fn crossed(lines: &Lines) -> Vec<(i64, i64)> {
    lines.found.iter().flat_map(|(line, crossings)| crossings.on.iter().chain(&crossings.off).map(|found| (*line, *found))).collect()
}

/// 単調な片の (行の交わり, 列の交わり)。
fn walked(from: At, control: At, to: At) -> (Vec<(i64, i64)>, Vec<(i64, i64)>) {
    let (mut rows, mut columns) = (Lines::default(), Lines::default());
    Walk::new(from, control, to).unwrap().trace(&mut rows, &mut columns);
    (crossed(&rows), crossed(&columns))
}

#[test]
fn the_worked_pieces_cross_the_measured_columns() {
    // 縮めた式。
    let (rows, columns) = walked(at(0, 0), at(20, 300), at(200, 400));
    assert_eq!(rows, [(0, 0), (1, 0), (2, 0), (3, 1), (4, 1), (5, 2)]);
    assert_eq!(columns, [(0, 3), (1, 5), (2, 6)]);
    // 丸めの無い式、右上と右下。
    assert_eq!(walked(at(0, 0), at(100, 16), at(120, 96)), (vec![(0, 1)], vec![(0, 0), (1, 1)]));
    assert_eq!(walked(at(0, 0), at(120, -16), at(120, -96)), (vec![(-1, 1)], vec![(0, 0), (1, -1)]));
    // 長さの精度を落とす大きな片。
    let (rows, _) = walked(at(-100, 0), at(900, 200), at(1400, 1800));
    assert_eq!(rows.len(), 28);
    assert_eq!(rows[..13], [(0, 0), (1, 3), (2, 5), (3, 7), (4, 8), (5, 9), (6, 10), (7, 11), (8, 12), (9, 13), (10, 14), (11, 14), (12, 15)]);
    assert_eq!(rows[27], (27, 22));
    // 横の極値で二つに分かれる曲線。
    let mut scan = Scan::default();
    let mut vertices = Vertices { before: None, now: at(0, 0), second: None };
    scan.curve(&mut vertices, at(0, 0), at(300, 300), at(0, 1000)).unwrap();
    let columns: Vec<i64> = crossed(&scan.rows).into_iter().map(|(_, column)| column).collect();
    assert_eq!(columns, [0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 0, 0]);
}

/// 曲線の上の点だけの輪郭。
fn corners(points: &[(i64, i64)]) -> Vec<Point> {
    points.iter().map(|(x, y)| Point { x: *x, y: *y, on: true }).collect()
}

/// 灯った標本 (行, 列) の並び。
fn lit(scan: &Scan, dropout: Dropout) -> Vec<(i64, i64)> {
    scan.spans(dropout).unwrap().into_iter().flat_map(|(row, spans)| spans.into_iter().flat_map(move |(start, end)| (start..end).map(move |column| (row, column)))).collect()
}

#[test]
fn a_thin_stroke_keeps_a_sample() {
    // 列 0 と 1 の真ん中 (32 と 96) の間の縦の線と、行 0 と 1 の真ん中の間の横の線。先端の行と列は補わない。
    // SCANTYPE 0 は先端も補う。
    let upright = |rows: std::ops::RangeInclusive<i64>| rows.map(|row| (row, 0)).collect::<Vec<_>>();
    let level = |columns: std::ops::RangeInclusive<i64>| columns.map(|column| (0, column)).collect::<Vec<_>>();
    for (corners_of, filled, whole) in [([(40, 0), (40, 640), (60, 640), (60, 0)], upright(1..=8), upright(0..=9)), ([(0, 40), (0, 60), (640, 60), (640, 40)], level(1..=8), level(0..=9))] {
        let mut scan = Scan::default();
        scan.contour(&corners(&corners_of)).unwrap();
        assert_eq!(lit(&scan, Dropout::Off), []);
        assert_eq!(lit(&scan, Dropout::WithoutStubs), filled);
        assert_eq!(lit(&scan, Dropout::WithStubs), whole);
    }
    // 標本の真ん中に当たる線には何も足さない。
    let mut thick = Scan::default();
    thick.contour(&corners(&[(20, 0), (20, 640), (60, 640), (60, 0)])).unwrap();
    assert_eq!(lit(&thick, Dropout::WithoutStubs), lit(&thick, Dropout::Off));
}

#[test]
fn the_smart_dropout_lights_the_nearer_sample() {
    // 列 0 と 1 の真ん中の間の細い縦の線。二つの交わりの真ん中が 64 より右なら列 1、以下なら列 0。
    for (left, right, column) in [(40, 60, 0), (62, 66, 0), (66, 90, 1)] {
        let mut scan = Scan::filling(Dropout::SmartWithStubs);
        scan.contour(&corners(&[(left, 0), (left, 640), (right, 640), (right, 0)])).unwrap();
        assert_eq!(lit(&scan, Dropout::SmartWithStubs), (0..=9).map(|row| (row, column)).collect::<Vec<_>>());
    }
    // 位置を覚えない走査は答えない。
    assert_eq!(Scan::default().spans(Dropout::SmartWithStubs), None);
}

/// 同じ列で縦に隣り合う二つの細い横の線は、上の線だけが標本を持つ (上から順に見て、足した標本も灯りに数える)。
#[test]
fn the_upper_of_two_thin_strokes_is_kept() {
    let stroke = |y: i64| corners(&[(0, y), (0, y + 10), (640, y + 10), (640, y)]);
    let kept = |strokes: &[Vec<Point>]| {
        let mut scan = Scan::default();
        for stroke in strokes {
            scan.contour(stroke).unwrap();
        }
        lit(&scan, Dropout::WithoutStubs)
    };
    let row = |row: i64| (1..9).map(|column| (row, column)).collect::<Vec<_>>();
    assert_eq!(kept(&[stroke(40)]), row(0));
    assert_eq!(kept(&[stroke(40), stroke(104)]), row(1));
}

/// `p` から `q` への辺に対する点 `at` の側 (正は左、0 は辺の上)。
fn side(p: At, q: At, at: At) -> i64 {
    ((q.0 - p.0) * (at.1 - p.1) - (q.1 - p.1) * (at.0 - p.0)).0
}

proptest! {
    /// 頂点が真ん中の行に乗らない時計回りの三角形は、辺の上も含む内側の真ん中だけを灯す。
    #[test]
    fn straight_edges_light_the_centers_on_both_sides(points in prop::array::uniform3((-700i64..700, -700i64..700))) {
        let placed = |(x, y): (i64, i64)| at(x, y);
        let [a, b, c] = points;
        let area = side(placed(a), placed(b), placed(c));
        prop_assume!(points.iter().all(|(_, y)| y.rem_euclid(64) != 32) && area != 0);
        let turned = if area < 0 { [a, b, c] } else { [a, c, b] };
        let mut scan = Scan::default();
        scan.contour(&corners(&turned)).unwrap();
        let [a, b, c] = turned.map(placed);
        let mut want = Vec::new();
        for row in -12i64..12 {
            for column in -12i64..12 {
                let center = (center(column), center(row));
                if [(a, b), (b, c), (c, a)].iter().all(|(p, q)| side(*p, *q, center) <= 0) {
                    want.push((row, column));
                }
            }
        }
        prop_assert_eq!(lit(&scan, Dropout::Off), want);
    }

    /// 任意の二次曲線の行の交わりは、放物線の正しい交わりから標本の 1/4 を超えて離れた真ん中では間違えない (縦に寝た所を除く)。
    #[test]
    fn curves_stay_near_the_exact_parabola(ends in prop::array::uniform2((-900i32..900, -900i32..900)), control in (-900i32..900, -900i32..900)) {
        let [from, to] = ends;
        let whole = |(x, y): (i32, i32)| at(i64::from(x), i64::from(y));
        let mut scan = Scan::default();
        let mut vertices = Vertices { before: None, now: whole(from), second: None };
        scan.curve(&mut vertices, whole(from), whole(control), whole(to)).unwrap();
        // y(t) = y0 + 2 b t + a t^2。
        let (start, turn, end) = (f64::from(from.1), f64::from(control.1), f64::from(to.1));
        let (b, a) = (turn - start, start - 2.0 * turn + end);
        let across = |t: f64| f64::from(from.0) * (1.0 - t) * (1.0 - t) + 2.0 * f64::from(control.0) * t * (1.0 - t) + f64::from(to.0) * t * t;
        for row in -15i32..15 {
            let line = 64.0 * f64::from(row) + 32.0;
            let height = line - start;
            let spread = b * b + a * height;
            // 極値の近くの行と、端や分ける点が真ん中に乗りうる行は、交わりの数が丸めで決まるので比べない。
            let clear = |y: f64| (y - line).abs() > 2.0;
            if a == 0.0 || spread < 1e5 || !clear(start) || !clear(end) {
                continue;
            }
            let mut exact: Vec<f64> = [(-b + spread.sqrt()) / a, (-b - spread.sqrt()) / a].into_iter().filter(|t| (0.0..=1.0).contains(t)).map(across).collect();
            exact.sort_by(f64::total_cmp);
            let mut found: Vec<i64> = scan.rows.found.get(&i64::from(row)).map_or(Vec::new(), |crossings| crossings.on.iter().chain(&crossings.off).copied().collect());
            found.sort_unstable();
            prop_assert_eq!(found.len(), exact.len());
            for (column, x) in found.iter().zip(exact) {
                // 番号 k は、真ん中 k - 1 (64 k - 32) から k (64 k + 32) の間の交わり。
                let left = 64.0 * f64::from(i32::try_from(*column).unwrap()) - 32.0;
                prop_assert!(x > left - 16.0 && x < left + 80.0, "行 {} の列 {} と {}", row, column, x);
            }
        }
    }
}

#[test]
fn a_reversed_overlap_is_lit() {
    // 左の箱の右の辺より右から次の箱の辺が上る所: 並べた組は (終わり, 始まり) の順になり、Windows は間の標本を灯す
    // (高さ 29 の U+7589、guest/glyphsizes.golden)。
    let mut scan = Scan::default();
    scan.contour(&corners(&[(0, 0), (192, 0), (192, 64), (0, 64)])).unwrap();
    assert_eq!(lit(&scan, Dropout::Off), [(0, 0), (0, 1), (0, 2)]);
}

#[test]
fn a_midpoint_between_two_controls_rounds_by_the_rule() {
    for (midpoint, expected) in [(Midpoint::Upward, at(2, -1)), (Midpoint::Downward, at(1, -2))] {
        assert_eq!(Scan::rounding(midpoint).middle(at(1, -2), at(2, -1)), expected, "{midpoint:?}");
    }
}

proptest! {
    /// 位置を覚える走査は、他の補い方では覚えない走査と同じ灯りで、SCANTYPE 4 の灯りは灯りの数が SCANTYPE 0 と同じ。
    #[test]
    fn the_positions_change_only_the_smart_dropout(left in 0i64..300, wide in 1i64..80, tall in 64i64..600) {
        let outline = corners(&[(left, 0), (left, tall), (left.saturating_add(wide), tall), (left.saturating_add(wide), 0)]);
        let mut plain = Scan::default();
        let mut smart = Scan::filling(Dropout::SmartWithStubs);
        plain.contour(&outline).unwrap();
        smart.contour(&outline).unwrap();
        for dropout in [Dropout::Off, Dropout::WithStubs, Dropout::WithoutStubs] {
            prop_assert_eq!(lit(&plain, dropout), lit(&smart, dropout));
        }
        prop_assert_eq!(lit(&smart, Dropout::SmartWithStubs).len(), lit(&plain, Dropout::WithStubs).len());
    }
}
