//! 点・線・多角形の覆う画素の性質。

use super::*;

/// 大きさ 16 の面へ `act` が描いた画素 (列、行)。
fn touched<F: FnOnce(&mut [u8], Plane, Rect, &mut Pipe<'_>) -> bool>(view: Rect, act: F) -> Option<Vec<[f64; 2]>> {
    let plane = Plane::surface(Size { width: 16, height: 16 }, Format::Rgb565)?;
    let mut bytes = vec![0; usize::try_from(plane.bytes()).ok()?];
    let mut pipe = Pipe { texture: None, blend: None, alpha_test: None, depth: None, fog: None };
    if !act(&mut bytes, plane, view, &mut pipe) {
        return None;
    }
    let mut found = Vec::new();
    for y in 0..16u32 {
        for x in 0..16u32 {
            if plane.get(&bytes, Point { x, y })? != 0 {
                found.push([f64::from(x), f64::from(y)]);
            }
        }
    }
    Some(found)
}

const VIEW: Rect = Rect { left: 0, top: 0, right: 16, bottom: 16 };

/// 線の画素の中心の、線分からの隔たりの上限: 進む向きに端から一画素、横に半画素。
const REACH: f64 = 1.2;

/// 画面の位置 (16 分の一の刻み)。
fn spot() -> impl Strategy<Value = [f32; 2]> {
    prop::array::uniform2(-64..=320i16).prop_map(|at| at.map(|at| f32::from(at) / 16.0))
}

/// 点 `at` と線分の隔たり。
fn away([x, y]: [f64; 2], [from, to]: [[f32; 2]; 2]) -> f64 {
    let ([x0, y0], [x1, y1]) = (from.map(f64::from), to.map(f64::from));
    let (across, down) = (x1 - x0, y1 - y0);
    let length = across * across + down * down;
    let share = if length > 0.0 { (((x - x0) * across + (y - y0) * down) / length).clamp(0.0, 1.0) } else { 0.0 };
    libm::hypot(x - (x0 + share * across), y - (y0 + share * down))
}

/// 線分 `ends` の上の、画面の端から離れた点の近くに、描いた画素が必ずあるか。
/// 実機は、画面の外の負の位置から始まる傾き 1 の線を一画素ずらすので、その線だけは一画素遠くまで見る。
fn covered(drawn: &[[f64; 2]], [from, to]: [[f32; 2]; 2]) -> bool {
    let lean = f64::from((to[0] - from[0]).abs() - (to[1] - from[1]).abs()).abs();
    let reach = if lean <= 0.125 { REACH + 1.0 } else { REACH };
    (0..=64u8).all(|step| {
        let share = f64::from(step) / 64.0;
        let at = [0, 1].map(|axis: usize| f64::from(from[axis]) * (1.0 - share) + f64::from(to[axis]) * share);
        let is_edge = at.iter().any(|at| !(1.0..=14.0).contains(at)) || [from, to].iter().any(|tip| libm::hypot(at[0] - f64::from(tip[0]), at[1] - f64::from(tip[1])) < 1.5);
        is_edge || drawn.iter().any(|[x, y]| libm::hypot(x - at[0], y - at[1]) <= reach)
    })
}

proptest! {
    /// 線は、隙間なく線分に沿った画素だけを、描く範囲の中に描く。終わりの画素を描かなくても、減るのは終わりの一つだけ。
    #[test]
    fn lines_follow_their_ends(ends in [spot(), spot()], right in 1..=16i32) {
        let view = Rect { right, ..VIEW };
        let line = |last: bool| touched(view, |bytes, plane, view, pipe| rasterize_line(bytes, plane, (ends.map(|at| Vertex { at, ..vertex(u32::MAX) }), SHADING), view, pipe, last).is_ok());
        let (Some(drawn), Some(open)) = (line(true), line(false)) else { return Err(TestCaseError::fail("描けない")) };
        for at in &drawn {
            prop_assert!(at[0] < f64::from(right) && away(*at, ends) < REACH, "{at:?}");
        }
        prop_assert!(right < 16 || covered(&drawn, ends));
        let missing: Vec<_> = drawn.iter().filter(|at| !open.contains(at)).collect();
        prop_assert!(open.iter().all(|at| drawn.contains(at)) && missing.len() <= 1);
        prop_assert!(missing.iter().all(|at| away(**at, [ends[1]; 2]) < 2.5));
    }

    /// 塗る三角形は、辺から離れた画素を、中なら全て塗り、外なら一つも塗らない。面の右の端に掛かる帯は次の行の初めへ続くので、そのときの初めの列は見ない。
    #[test]
    fn solid_triangles_fill_their_inside(ends in [spot(), spot(), spot()]) {
        let corners = ends.map(|at| Vertex { at, ..vertex(u32::MAX) });
        let sides = whole_triangle(&corners);
        let drawn = touched(VIEW, |bytes, plane, view, pipe| rasterize_polygon(bytes, plane, (&sides, SHADING), view, pipe, (Fill::Solid, true)).is_ok());
        let Some(drawn) = drawn else { return Err(TestCaseError::fail("描けない")) };
        let [a, b, c] = ends;
        let spills = ends.iter().any(|[x, _]| *x > 15.0);
        for y in 0..16u8 {
            for x in u8::from(spills)..16 {
                let at = [f64::from(x), f64::from(y)];
                if [[a, b], [b, c], [c, a]].iter().any(|ends| away(at, *ends) < REACH) {
                    continue;
                }
                let turn = |from: [f32; 2], to: [f32; 2]| {
                    let ([x0, y0], [x1, y1]) = (from.map(f64::from), to.map(f64::from));
                    (x1 - x0) * (at[1] - y0) - (y1 - y0) * (at[0] - x0)
                };
                let turns = [turn(a, b), turn(b, c), turn(c, a)];
                let is_in = turns.iter().all(|turn| *turn > 0.0) || turns.iter().all(|turn| *turn < 0.0);
                prop_assert_eq!(drawn.contains(&at), is_in, "{:?}", at);
            }
        }
    }

    /// 点だけの図形は全ての頂点を、辺だけの図形は元の辺だけを描く。切った三角形は五角形まである。
    #[test]
    fn hollow_shapes_draw_their_own_parts(corners in prop::collection::vec((spot(), any::<bool>()), 3..=5)) {
        let sides: Vec<Side> = corners.iter().map(|&(at, own)| Side { vertex: Vertex { at, ..vertex(u32::MAX) }, own, spills: false }).collect();
        let draw = |fill: Fill| touched(VIEW, |bytes, plane, view, pipe| rasterize_polygon(bytes, plane, (&sides, SHADING), view, pipe, (fill, true)).is_ok());
        let (Some(points), Some(edges)) = (draw(Fill::Points), draw(Fill::Edges)) else { return Err(TestCaseError::fail("描けない")) };
        let mut expected: Vec<[f64; 2]> = corners.iter().map(|(at, _)| at.map(|at| f64::from((at + 0.5).floor()))).filter(|at| at.iter().all(|at| (0.0..16.0).contains(at))).collect();
        expected.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
        expected.dedup();
        prop_assert_eq!(points, expected);

        let kept: Vec<[[f32; 2]; 2]> = sides.iter().zip(sides.iter().cycle().skip(1)).filter(|(side, _)| side.own).map(|(from, to)| [from.vertex.at, to.vertex.at]).collect();
        prop_assert!(edges.iter().all(|at| kept.iter().any(|ends| away(*at, *ends) < REACH)));
        prop_assert!(kept.iter().all(|ends| covered(&edges, *ends)));
    }
}
