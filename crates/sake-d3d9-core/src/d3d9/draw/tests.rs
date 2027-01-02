//! Direct3D 9 の描画の組み立ての性質。ゲストも装置も動かさず、状態の表と頂点のバイト列から面の画素までを確かめる。

use sake_raster::geom::Size;
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use crate::d3d9::bits::{A8R8G8B8, X8R8G8B8};
use super::vertices::Vertex;
use super::{Covering, Drawn, Figure, Lines, Plan, Primitive, Refusal, Scene};
use crate::d3d9::state::{Key, Layout, State};
use crate::d3d9::surface::{Shape, Viewport};
use sake_raster::drawing::Drawing;
use sake_raster::geom::{Point, Rect};

/// 描く先の一辺。
const SIDE: u16 = 48;
/// 頂点一つのバイト数 (XYZRHW | DIFFUSE | TEX1)。
const STRIDE: usize = 28;
/// CULLMODE の、裏向きも描く値。
const CULL_NONE: u32 = 1;
/// CULLMODE の、最初の値。
const CULL_COUNTER_CLOCKWISE: u32 = 3;

/// 描く先の形。
fn target(format: u32) -> Shape {
    Shape { format, usage: 1, pool: 0, width: SIDE.into(), height: SIDE.into(), depth: 1 }
}

/// 変換した頂点を描く、最初の値の装置の状態。
fn state(cull: u32) -> State {
    let mut state = State::new(false, Size { width: SIDE.into(), height: SIDE.into() });
    for (key, words) in [(Key::Layout, Layout::Form(0x144).words().to_vec()), (Key::Render(22), vec![cull])] {
        assert_eq!(state.put(key, words.as_slice().into()), None, "据えていなかった");
    }
    state
}

/// `state` の装置で、深度の面も数えるクエリも無しに描く場面。
fn scene(state: &State) -> Scene<'_> {
    Scene { state, target: target(X8R8G8B8), depth: Covering::Absent, counted: false }
}

/// 1/16 画素の位置 `at` の白い頂点。
fn vertex((x, y): (i16, i16)) -> [u8; STRIDE] {
    let [x, y] = [x, y].map(|at| (f32::from(at) / 16.0).to_bits());
    let words = [x, y, 0.5f32.to_bits(), 1.0f32.to_bits(), 0xFFFF_FFFF, 0, 0];
    let mut bytes = [0; STRIDE];
    for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *slot = word.to_le_bytes();
    }
    bytes
}

/// 頂点の並びのバイト列。
fn bytes(points: &[(i16, i16)]) -> Vec<u8> {
    points.iter().copied().flat_map(vertex).collect()
}

/// `state` の装置で `points` の `kind` を描く命令。
fn drawn(state: &State, kind: Primitive, points: &[(i16, i16)]) -> Drawn {
    Plan::new(scene(state), Figure::Triangles(kind), &bytes(points), STRIDE).and_then(|plan| plan.strokes(None)).expect("測った組")
}

/// 命令を塗った面の、画素ごとに塗ったか。
fn painted(drawn: Drawn) -> Vec<bool> {
    let mut face = Drawing::new(sake_raster::geom::Size { width: SIDE, height: SIDE }, false);
    for stroke in drawn.strokes {
        face.add(stroke);
    }
    face.pixels().as_chunks::<4>().0.iter().map(|[blue, ..]| *blue != 0).collect()
}

/// 塗った画素の数。
fn count(painted: &[bool]) -> usize {
    painted.iter().filter(|on| **on).count()
}

/// 面の中と周りの、1/16 画素の位置。
fn point() -> impl Strategy<Value = (i16, i16)> {
    (-200i16..1000, -200i16..1000)
}

/// 三角形を組む図形の並び。
fn kinds() -> impl Strategy<Value = Primitive> {
    prop_oneof![Just(Primitive::List), Just(Primitive::Strip), Just(Primitive::Fan)]
}

/// `points` の `kind` を、三角形の並びに開いた頂点。規則を、描画の組み立てとは別に書いたもの。
fn opened(kind: Primitive, points: &[(i16, i16)]) -> Vec<(i16, i16)> {
    match (kind, points) {
        (Primitive::List, _) => points.to_vec(),
        (Primitive::Strip, _) => points.windows(3).zip([false, true].into_iter().cycle()).flat_map(|(three, odd)| if odd { [three[1], three[0], three[2]] } else { [three[0], three[1], three[2]] }).collect(),
        (Primitive::Fan, [first, rest @ ..]) => rest.windows(2).flat_map(|two| [*first, two[0], two[1]]).collect(),
        (Primitive::Fan, []) => Vec::new(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2_000, failure_persistence: None, ..ProptestConfig::default() })]

    /// 隠れた面のクエリの数える画素の数は、塗った画素の数。
    #[test]
    fn the_count_is_the_number_of_painted_pixels(points in [point(), point(), point()]) {
        let drawn = drawn(&state(CULL_NONE), Primitive::List, &points);
        let covered = drawn.covered;
        prop_assert_eq!(usize::try_from(covered).expect("画素の数"), count(&painted(drawn)));
    }

    /// 描く先に収まる、辺を分け合う二つの三角形は、どの画素も二度塗らず、間を空けない: 平行四辺形を分ける対角線の選び方で、塗る画素は変わらない。
    /// 端を越える三角形は、実機と同じに一つずつ端で切り直して位置を丸めるので、分け合う辺が互いにずれうる。
    #[test]
    fn a_shared_edge_is_painted_exactly_once((x, y) in (0i16..100, 0i16..100), (w, h) in (1i16..=568, 1i16..=668), skew in 0i16..=100) {
        let moved = |by: &[i16]| by.iter().fold(x, |at, by| at.saturating_add(*by));
        let below = y.saturating_add(h);
        let [a, b, c, d] = [(x, y), (moved(&[w]), y), (moved(&[skew]), below), (moved(&[w, skew]), below)];
        let state = state(CULL_NONE);
        let one = drawn(&state, Primitive::Strip, &[a, b, c, d]);
        let other = drawn(&state, Primitive::Strip, &[b, d, a, c]);
        let covered = [one.covered, other.covered].map(|covered| usize::try_from(covered).expect("画素の数"));
        let (one, other) = (painted(one), painted(other));
        prop_assert_eq!(covered, [count(&one), count(&other)]);
        prop_assert_eq!(one, other);
    }

    /// 帯と扇は、同じ三角形を並びに開いて描くのと同じ画素を塗る。裏向きの三角形を捨てるときも同じ (帯の奇数番の三角形も向きが揃う)。
    #[test]
    fn strips_and_fans_paint_what_the_opened_list_paints(kind in kinds(), points in vec(point(), 0..9), cull in prop_oneof![Just(CULL_NONE), Just(CULL_COUNTER_CLOCKWISE)]) {
        let state = state(cull);
        let (short, long) = (drawn(&state, kind, &points), drawn(&state, Primitive::List, &opened(kind, &points)));
        prop_assert_eq!(short.covered, long.covered);
        prop_assert_eq!(painted(short), painted(long));
    }

    /// 視野の外の画素は塗らない。頂点が全て視野の中なら、面の全体の視野と同じ画素を塗る (実機は、視野の端を越える三角形を端で切り直すので、
    /// 中の画素も変わりうる)。
    #[test]
    fn a_viewport_keeps_the_pixels_inside_it(points in prop_oneof![vec(point(), 3..7), vec((320i16..480, 320i16..480), 3..7)], (left, top) in (0u32..20, 0u32..20), (width, height) in (0u32..60, 0u32..60)) {
        let mut state = state(CULL_NONE);
        let whole = painted(drawn(&state, Primitive::Fan, &points));
        let viewport = Viewport::new([left, top, width, height, 0, 1.0f32.to_bits()]);
        prop_assert_eq!(state.put(Key::Viewport, viewport.words().as_slice().into()), None);
        let cut = painted(drawn(&state, Primitive::Fan, &points));
        let within = |at: i16, start: u32, len: u32| {
            let ends = [start, start.saturating_add(len).min(SIDE.into())].map(|end| i64::from(end).saturating_mul(16));
            (ends[0]..=ends[1]).contains(&i64::from(at))
        };
        let crossing = !points.iter().all(|(x, y)| within(*x, left, width) && within(*y, top, height));
        let area = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let places = (0..u32::from(SIDE)).flat_map(|y| (0..u32::from(SIDE)).map(move |x| (x, y)));
        for ((x, y), (whole, cut)) in places.zip(whole.into_iter().zip(cut)) {
            let inside = area.contains(Point { x, y });
            prop_assert!(inside || !cut, "({}, {})", x, y);
            prop_assert!(crossing || cut == whole, "({}, {})", x, y);
        }
    }

    /// どのバイト列と大きさでも、組み立ては止まらずに答える。
    #[test]
    fn any_bytes_get_an_answer(vertices in vec(any::<u8>(), 0..200), stride in 0usize..64, kind in kinds(), form in prop_oneof![Just(0x144u32), Just(0x1C4), Just(0x44), Just(0x004), any::<u32>()]) {
        let mut state = state(CULL_NONE);
        prop_assert_eq!(state.put(Key::Layout, Layout::Form(form).words().as_slice().into()), None);
        match Plan::new(scene(&state), Figure::Triangles(kind), &vertices, stride).and_then(|plan| plan.strokes(None)) {
            Ok(_) => prop_assert!(Vertex::from_fvf(form).is_some_and(|vertex| stride >= vertex.bytes())),
            Err(refusal) => prop_assert_eq!(refusal, Refusal::Vertex),
        }
    }
}

/// 測っていない組は、その理由で拒む。
#[test]
fn unmeasured_scenes_are_refused() {
    let plan = |scene: Scene<'_>| Plan::new(scene, Figure::Triangles(Primitive::List), &bytes(&[(0, 0), (160, 0), (0, 160)]), STRIDE).map(|_| ());
    let plain = state(CULL_NONE);
    assert_eq!(plan(scene(&plain)), Ok(()));
    assert_eq!(plan(Scene { depth: Covering::Short, state: &with(&plain, 7, 0), ..scene(&plain) }), Err(Refusal::Depth));
    assert_eq!(plan(Scene { depth: Covering::Whole, state: &with(&plain, 7, 0), ..scene(&plain) }), Ok(()));
    assert_eq!(plan(Scene { depth: Covering::Whole, state: &with(&plain, 7, 1), ..scene(&plain) }), Err(Refusal::State));
    assert_eq!(plan(scene(&with(&plain, 8, 2))), Err(Refusal::State), "線で描く");
    let tested = with(&with(&plain, 15, 1), 25, 7);
    let on = |format: u32, counted: bool| plan(Scene { state: &tested, target: target(format), depth: Covering::Absent, counted });
    assert_eq!(on(X8R8G8B8, false), Err(Refusal::State));
    assert_eq!(on(A8R8G8B8, false), Ok(()));
    assert_eq!(on(A8R8G8B8, true), Err(Refusal::CountedAlphaTest));
    assert_eq!([0, 7].map(Figure::from_word), [Ok(None); 2]);
    assert_eq!(Figure::from_word(8), Err(Refusal::Primitive));
    assert_eq!(Figure::from_word(1), Ok(Some(Figure::Points)));
    assert_eq!([2, 3].map(Figure::from_word), [Lines::List, Lines::Strip].map(|lines| Ok(Some(Figure::Lines(lines)))));
}

/// 線は、測った組だけを描き、他はその理由で拒む。
#[test]
fn unmeasured_line_scenes_are_refused() {
    let plan = |scene: Scene<'_>| Plan::new(scene, Figure::Lines(Lines::Strip), &bytes(&[(0, 0), (160, 0), (0, 160)]), STRIDE).and_then(|plan| plan.strokes(None)).map(|drawn| drawn.strokes.len());
    let plain = state(CULL_NONE);
    assert_eq!(plan(scene(&plain)), Ok(2));
    assert_eq!(plan(Scene { counted: true, ..scene(&plain) }), Err(Refusal::State), "覆う画素を数えている");
    assert_eq!(plan(Scene { target: target(A8R8G8B8), ..scene(&plain) }), Err(Refusal::State), "アルファのある描く先");
    assert_eq!(plan(scene(&with(&plain, 176, 1))), Err(Refusal::State), "アンチエイリアスの線");
    assert_eq!(plan(scene(&with(&with(&with(&plain, 27, 1), 19, 5), 20, 6))), Err(Refusal::State), "混ぜる");
}

/// 点は、測った組だけを描き、他はその理由で拒む。
#[test]
fn unmeasured_point_scenes_are_refused() {
    let plan = |scene: Scene<'_>| Plan::new(scene, Figure::Points, &bytes(&[(0, 0), (160, 0), (0, 160)]), STRIDE).and_then(|plan| plan.strokes(None)).map(|drawn| drawn.strokes.len());
    let plain = state(CULL_NONE);
    assert_eq!(plan(scene(&plain)), Ok(3));
    assert_eq!(plan(Scene { counted: true, ..scene(&plain) }), Err(Refusal::State), "覆う画素を数えている");
    assert_eq!(plan(scene(&with(&plain, 156, 1))), Err(Refusal::State), "点に貼る絵");
    assert_eq!(plan(scene(&with(&plain, 157, 1))), Err(Refusal::State), "点の大きさの縮小");
    assert_eq!(plan(scene(&with(&plain, 154, f32::NAN.to_bits()))), Err(Refusal::State), "数でない大きさ");
    let indexed = Plan::new(scene(&plain), Figure::Points, &bytes(&[(0, 0)]), STRIDE).and_then(|plan| plan.indexed(Figure::Points, &[0])).map(|_| ());
    assert_eq!(indexed, Err(Refusal::Primitive));
}

/// 測った形の頂点のバイト数は、形の語の足し算。他の形は拒む。
#[test]
fn every_measured_form_has_its_bytes() {
    let measured = [(0x002, 12), (0x042, 16), (0x102, 20), (0x142, 24), (0x004, 16), (0x044, 20), (0x084, 20), (0x0C4, 24), (0x104, 24), (0x144, 28), (0x184, 28), (0x1C4, 32), (0x204, 32), (0x244, 36)];
    for form in 0..0x1000 {
        let wanted = measured.iter().find(|(known, _)| *known == form).map(|(_, bytes)| *bytes);
        assert_eq!(Vertex::from_fvf(form).map(Vertex::bytes), wanted, "{form:#x}");
    }
}

/// 行列で変換する頂点は、測った状態だけを描く。
#[test]
fn unmeasured_transforms_are_refused() {
    let plain = with(&state(CULL_NONE), 137, 0);
    let moved = |base: &State| {
        let mut made = with(base, 137, base.word(Key::Render(137)).unwrap());
        assert_eq!(made.put(Key::Layout, Layout::Form(0x142).words().as_slice().into()), None);
        made
    };
    let vertices: Vec<u8> = [[-0.5f32, 0.5], [0.5, 0.5], [-0.5, -0.5]].iter().flat_map(|[x, y]| {
        [*x, *y, 0.5, f32::from_bits(0xFFFF_FFFF), 0.0, 0.0].into_iter().flat_map(f32::to_le_bytes)
    }).collect();
    let plan = |state: &State| Plan::new(scene(state), Figure::Triangles(Primitive::List), &vertices, 24).and_then(|plan| plan.strokes(None)).map(|drawn| drawn.strokes.len());
    assert_eq!(plan(&moved(&plain)), Ok(1));
    for (number, value) in [(137, 1), (151, 1), (152, 1), (136, 0)] {
        assert_eq!(plan(&moved(&with(&plain, number, value))), Err(Refusal::State), "{number}");
    }
}

/// 同次座標の逆数の違う三角形は、テクスチャも色の違いも無いときだけ描く。
#[test]
fn uneven_depths_are_drawn_only_when_nothing_is_interpolated() {
    let points = |rhws: [f32; 3], colors: [u32; 3]| -> Vec<u8> {
        let places = [(0, 0), (160, 0), (0, 160)];
        places.into_iter().zip(rhws).zip(colors).flat_map(|((at, rhw), color)| {
            let mut bytes = vertex(at);
            bytes[12..16].copy_from_slice(&rhw.to_le_bytes());
            bytes[16..20].copy_from_slice(&color.to_le_bytes());
            bytes
        }).collect()
    };
    let plain = state(CULL_NONE);
    let plan = |bytes: Vec<u8>| Plan::new(scene(&plain), Figure::Triangles(Primitive::List), &bytes, STRIDE).map(|_| ());
    assert_eq!(plan(points([0.5; 3], [1, 2, 3])), Ok(()));
    assert_eq!(plan(points([1.0, 0.5, 0.25], [7; 3])), Ok(()));
    assert_eq!(plan(points([1.0, 0.5, 0.25], [7, 7, 8])), Err(Refusal::Vertex));
    assert_eq!(plan(points([1.0, 0.0, 1.0], [7; 3])), Err(Refusal::Vertex));
}

/// `base` の描画の状態の番号 `number` を `value` にした状態。
fn with(base: &State, number: u32, value: u32) -> State {
    let mut state = State::new(false, Size { width: SIDE.into(), height: SIDE.into() });
    for (key, words) in base.values.iter().map(|(key, words)| (*key, words.clone())).chain([(Key::Render(number), value.into())]) {
        assert_eq!(state.put(key, words), None, "オブジェクトは据えていない");
    }
    state
}
