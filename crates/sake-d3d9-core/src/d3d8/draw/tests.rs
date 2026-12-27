//! Direct3D 8 の描画の組み立ての性質。ゲストも装置も動かさず、状態の表と頂点のバイト列から面の画素までを確かめる。

use crate::d3d8::draw::Call;
use crate::d3d8::draw::Indices;
use sake_raster::geom::Size;
use super::{Held, Plan, Refusal, Scene, bound, index_range, is_skipped};
use sake_raster::shading::indices::Width;
use crate::d3d8::update::Layout as Kind;
use crate::d3d8::state::tests::{PLAIN, change, steps};
use crate::d3d8::pipeline::{process, shaded_view, stages_on};
use crate::d3d8::state::{Key, SOFTWARE_VERTICES, Setup, State, Values, full_view};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_raster::fixed3d::{Format, Layout, Level, Shaded, Target};

/// 描く先の一辺。
const SIDE: u16 = 32;
/// 頂点一つのバイト数 (XYZRHW | DIFFUSE)。
const STRIDE: u32 = 20;
/// D3DFMT_X8R8G8B8。
const X8R8G8B8: u32 = 22;
/// D3DFMT_P8。
const P8: u32 = 41;
/// D3DPT_TRIANGLELIST・D3DPT_TRIANGLESTRIP・D3DPT_TRIANGLEFAN。
const LIST: u32 = 4;
const STRIP: u32 = 5;
const FAN: u32 = 6;

/// 変換した頂点を、両向きとも描く装置の状態。
fn state() -> State {
    let mut state = State::new(Values::new(), PLAIN);
    let view = vec![0, 0, SIDE.into(), SIDE.into(), 0, 1.0f32.to_bits()];
    change(&mut state, &[(Key::VertexShader, vec![0x44]), (Key::Render(22), vec![1]), (Key::Viewport, view)]);
    state
}

/// テクスチャも深度の面も無い場面。
fn scene(state: &State) -> Scene<'_> {
    Scene { state, textures: &[], palette: None, depth: None, shader: None }
}

/// 1/16 画素の位置の白い頂点の並び。
fn bytes(points: &[(i16, i16)]) -> Vec<u8> {
    points.iter().flat_map(|(x, y)| {
        let [x, y] = [x, y].map(|at| (f32::from(*at) / 16.0).to_bits());
        [x, y, 0.5f32.to_bits(), 1.0f32.to_bits(), 0xFFFF_FFFF].into_iter().flat_map(u32::to_le_bytes)
    }).collect()
}

/// 固定の計算の頂点の形。頂点シェーダーの番号 (奇数) なら `None`。
fn fixed(state: &State) -> Option<u32> {
    Some(state.word(Key::VertexShader, 0)).filter(|handle| handle & 1 == 0)
}

/// 何も描いていない画素。
fn blank() -> Vec<u8> {
    let side = usize::from(SIDE);
    vec![0; side.saturating_mul(side).saturating_mul(4)]
}

/// 画素 `pixels` に描く先。
fn target(pixels: &mut [u8]) -> Target<'_> {
    Target { width: SIDE, height: SIDE, pitch: usize::from(SIDE) << 2, format: Format::of(X8R8G8B8).expect("描く先の形式"), pixels, depths: None }
}

/// `scene` の装置で、並び `pool` の番号 `order` の頂点を描いた画素。描けない組なら `None`。
fn painted(scene: &Scene<'_>, drawn: (u32, u32), pool: &[u8], order: &[u32]) -> Result<Option<Vec<u8>>, Refusal> {
    painted_from(scene, drawn, (pool, STRIDE), order)
}

/// 頂点が `stride` バイトおきの並び `pool` での [`painted`]。
fn painted_from(scene: &Scene<'_>, (kind, count): (u32, u32), (pool, stride): (&[u8], u32), order: &[u32]) -> Result<Option<Vec<u8>>, Refusal> {
    let mut pixels = blank();
    let Some(plan) = Plan::new(Call { kind, count, fvf: fixed(scene.state) })? else { return Ok(Some(pixels)) };
    let Some(reach) = plan.reach(order, stride, u32::try_from(pool.len()).ok())? else { return Ok(Some(pixels)) };
    let start = usize::try_from(reach.skip).expect("小さい並び");
    let vertices = &pool[start..start.saturating_add(usize::try_from(reach.len).expect("小さい並び"))];
    let drawn = plan.paint(scene, &mut target(&mut pixels), vertices, &reach)?;
    Ok(drawn.then_some(pixels))
}

/// 面の中と周りの、1/16 画素の位置。
fn point() -> impl Strategy<Value = (i16, i16)> {
    (-150i16..700, -150i16..700)
}

fn number(count: usize) -> u32 {
    u32::try_from(count).expect("少ない頂点")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 帯と扇は、同じ三角形を並びに開いて番号で描くのと同じ画素を塗る。裏向きを捨てるときも同じ。
    #[test]
    fn strips_and_fans_paint_what_the_opened_list_paints(fan: bool, points in vec(point(), 3..9), cull in 1u32..4) {
        let mut state = state();
        change(&mut state, &[(Key::Render(22), vec![cull])]);
        let triangles = number(points.len()).saturating_sub(2);
        let opened: Vec<u32> = (0..triangles).flat_map(|at| {
            let (next, last) = (at.saturating_add(1), at.saturating_add(2));
            if fan { [0, next, last] } else if at.is_multiple_of(2) { [at, next, last] } else { [next, at, last] }
        }).collect();
        let every: Vec<u32> = (0..number(points.len())).collect();
        let pool = bytes(&points);
        let short = painted(&scene(&state), (if fan { FAN } else { STRIP }, triangles), &pool, &every);
        prop_assert_eq!(short, painted(&scene(&state), (LIST, triangles), &pool, &opened));
    }

    /// 裏向きを捨てる二つの向きは、三角形をどちらか一方だけが塗り、頂点を逆に回すと入れ替わる。
    #[test]
    fn each_winding_is_culled_by_one_side([a, b, c] in [point(), point(), point()]) {
        let on = |cull: u32, points: [(i16, i16); 3]| {
            let mut state = state();
            change(&mut state, &[(Key::Render(22), vec![cull])]);
            painted(&scene(&state), (LIST, 1), &bytes(&points), &[0, 1, 2]).expect("測った組").expect("描ける組")
        };
        let (both, right, left) = (on(1, [a, b, c]), on(2, [a, b, c]), on(3, [a, b, c]));
        let blank = |pixels: &[u8]| pixels.iter().all(|byte| *byte == 0);
        prop_assert!(blank(&right) || blank(&left));
        prop_assert_eq!(if blank(&right) { &left } else { &right }, &both);
        prop_assert_eq!((on(2, [a, c, b]), on(3, [a, c, b])), (left, right));
    }

    /// 番号で描くと、番号の頂点を初めから順に並べて描くのと同じ画素を塗る。
    #[test]
    fn indexed_drawing_paints_the_gathered_vertices(points in vec(point(), 1..12), picked in vec(any::<proptest::sample::Index>(), 3..13)) {
        let order: Vec<usize> = picked.iter().take(picked.len().saturating_sub(picked.len().wrapping_rem(3))).map(|index| index.index(points.len())).collect();
        let gathered: Vec<(i16, i16)> = order.iter().map(|index| points[*index]).collect();
        let (state, count) = (state(), number(order.len()).wrapping_div(3));
        let indexed = painted(&scene(&state), (LIST, count), &bytes(&points), &order.iter().copied().map(number).collect::<Vec<u32>>());
        let plain = painted(&scene(&state), (LIST, count), &bytes(&gathered), &(0..number(order.len())).collect::<Vec<u32>>());
        prop_assert_eq!(indexed, plain);
    }

    /// 読む範囲は、番号の頂点の全てを含み、並びの外へ出ない。端の番号の頂点で始まり、終わる。
    #[test]
    fn the_reach_holds_every_indexed_vertex(order in prop_oneof![vec(0u32..50, 1..10), vec(any::<u32>(), 1..4)], stride in prop_oneof![Just(0u32), 1u32..64, any::<u32>()], length in proptest::option::of(prop_oneof![0u32..4000, any::<u32>()])) {
        let state = state();
        let plan = Plan::new(Call { kind: LIST, count: 1, fvf: fixed(&state) }).expect("測った形").expect("描くものがある");
        let start = |index: u32| u64::from(index).saturating_mul(stride.into());
        let (least, most) = (order.iter().min().copied().expect("在る"), order.iter().max().copied().expect("在る"));
        let end = start(most).saturating_add(STRIDE.into());
        let from = start(least);
        let len = end.saturating_sub(from);
        let bounded = length.is_none_or(|length| end <= length.into());
        match plan.reach(&order, stride, length) {
            Ok(Some(reach)) => {
                prop_assert!(bounded);
                prop_assert_eq!((u64::from(reach.skip), u64::from(reach.len)), (from, len));
                for (index, place) in order.iter().zip(&reach.order) {
                    prop_assert_eq!(from.saturating_add(start(number(*place))), start(*index));
                    prop_assert!(stride != 0 || *place == 0, "間が 0 なら読んだ頂点は一つ");
                }
            }
            Ok(None) => prop_assert!(false, "番号がある"),
            Err(refusal) => {
                prop_assert_eq!(refusal, Refusal::Vertex);
                prop_assert!(!bounded || from > u32::MAX.into() || len > u32::MAX.into());
            }
        }
    }

    /// 番号の範囲は、番号の頂点を全て含み、中の番号は初めの番号を足すと元に戻る。
    #[test]
    fn the_span_holds_every_indexed_vertex(order in prop_oneof![vec(0u32..50, 0..10), vec(any::<u32>(), 1..4)]) {
        let bounds = order.iter().min().zip(order.iter().max());
        match Plan::span(&order) {
            Ok(Some(span)) => {
                let (least, most) = bounds.expect("番号がある");
                prop_assert_eq!((span.least, u64::from(span.count)), (*least, u64::from(most.saturating_sub(*least)).saturating_add(1)));
                for (index, place) in order.iter().zip(&span.order) {
                    prop_assert_eq!(span.least.wrapping_add(number(*place)), *index);
                }
            }
            Ok(None) => prop_assert!(order.is_empty()),
            Err(refusal) => {
                prop_assert_eq!(refusal, Refusal::Vertex);
                prop_assert!(bounds.is_some_and(|(least, most)| most.saturating_sub(*least) == u32::MAX));
            }
        }
    }

    /// 番号の範囲は、番号のバッファの中にある時だけ決まる。
    #[test]
    fn index_ranges_stay_inside_the_buffer(long: bool, start in prop_oneof![0u32..50, any::<u32>()], count in prop_oneof![0u32..50, any::<u32>()], length in prop_oneof![0u32..300, any::<u32>()], exact: bool) {
        let (width, size) = if long { (Width::Long, 4u64) } else { (Width::Short, 2) };
        let (skip, len) = (size.saturating_mul(start.into()), size.saturating_mul(count.into()));
        let length = if exact { u32::try_from(skip.saturating_add(len)).unwrap_or(length) } else { length };
        let expected = (skip.saturating_add(len) <= length.into()).then_some((skip, len)).ok_or(Refusal::Vertex);
        prop_assert_eq!(index_range(width, Indices { start, count, length }).map(|(skip, len)| (u64::from(skip), u64::from(len))), expected);
    }

    /// どの状態と頂点のバイトでも、組み立ては止まらずに答える。
    #[test]
    fn any_state_gets_an_answer(steps in steps(), form in prop_oneof![Just(0x44u32), Just(0x142), any::<u32>()], kind in 0u32..8, pool in vec(any::<u8>(), 0..200), depth in proptest::option::of(prop_oneof![Just(75u32), Just(80)])) {
        let mut state = state();
        change(&mut state, &steps);
        change(&mut state, &[(Key::VertexShader, vec![form])]);
        let view = vec![0, 0, SIDE.into(), SIDE.into(), 0, 1.0f32.to_bits()];
        change(&mut state, &[(Key::Viewport, view)]);
        let answer = painted(&Scene { depth, ..scene(&state) }, (kind, 1), &pool, &[0, 1, 2]);
        prop_assert!(kind != 0 || answer.is_ok());
        prop_assert!(form & 1 == 0 || kind == 0 || matches!(answer, Err(Refusal::Vertex)));
        prop_assert!(kind != 7 || matches!(answer, Err(Refusal::Vertex | Refusal::Shader)));
    }
}

/// 番号の色のテクスチャは、パレットを据えていなければ何も描かない。据えていれば、その色で描く。
#[test]
fn an_indexed_texture_needs_its_palette() {
    let mut state = state();
    change(&mut state, &[(Key::Texture(0), vec![0x1234]), (Key::Stage(0, 1), vec![2])]);
    assert_eq!(bound(&state), [0x1234]);
    let texels = [7; 4];
    let held = [Some(Held { layout: Kind::Flat, format: P8, lod: 0, levels: vec![Some(vec![Level { width: 1, height: 1, pitch: 4, texels: &texels }])] })];
    let mut colors = [[0; 4]; 256];
    colors[7] = [0x10, 0x20, 0x30, 0xFF];
    let pool = bytes(&[(0, 0), (512, 0), (0, 512)]);
    let on = |textures, palette| painted(&Scene { textures, palette, ..scene(&state) }, (LIST, 1), &pool, &[0, 1, 2]);
    assert_eq!(on(&held, None), Ok(None));
    let drawn = on(&held, Some(&colors)).expect("測った組").expect("描いた");
    assert_eq!(drawn[..3], [0x30, 0x20, 0x10]);
    let cube = held.clone().map(|held| held.map(|held| Held { layout: Kind::Volume, ..held }));
    assert_eq!(on(&cube, Some(&colors)), Err(Refusal::Texture));
}

/// 頂点を CPU で処理する装置だけが、頂点の数 0 の番号付きの描画を飛ばす。
#[test]
fn only_software_devices_skip_empty_indexed_draws() {
    let mut state = state();
    assert!(!is_skipped(&state, 0));
    change(&mut state, &[(Key::Render(SOFTWARE_VERTICES), vec![1])]);
    assert!(is_skipped(&state, 0));
    assert!(!is_skipped(&state, 1));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 使う段の数は、色の演算が DISABLE の初めの段まで。標本できるテクスチャは、画素シェーダーがあれば全ての段。
    #[test]
    fn bound_textures_follow_the_used_stages(changes in steps(), off in 0..9u32, shader in prop_oneof![Just(0u32), 1..100u32]) {
        let mut state = State::new(Values::new(), PLAIN);
        change(&mut state, &changes);
        let ops: Vec<_> = (0..8u32).map(|stage| (Key::Stage(stage, 1), vec![if stage == off { 1 } else { 2 }])).collect();
        change(&mut state, &ops);
        change(&mut state, &[(Key::PixelShader, vec![shader])]);
        prop_assert_eq!(stages_on(&state), off.min(8));
        let used = if shader == 0 { off.min(8) } else { 8 };
        let expected: Vec<u32> = (0..used).map(|stage| state.word(Key::Texture(stage), 0)).collect();
        prop_assert_eq!(bound(&state), expected);
    }

    /// 描かずに済ませるのは、頂点をソフトウェアで処理する装置の、数が 0 の描画だけ。
    #[test]
    fn only_an_empty_software_draw_is_skipped(software in prop_oneof![Just(0u32), any::<u32>()], used in prop_oneof![Just(0u32), any::<u32>()]) {
        let mut state = State::new(Values::new(), PLAIN);
        change(&mut state, &[(Key::Render(SOFTWARE_VERTICES), vec![software])]);
        prop_assert_eq!(is_skipped(&state, used), used == 0 && software != 0);
    }

    /// 頂点シェーダーの出力の変換は、切り取りの面が有効なら答えず、ほかは今のビューポートと D3DRS_CLIPPING を返す。
    #[test]
    fn a_shaded_view_refuses_clip_planes(planes in prop_oneof![Just(0u32), 1..64u32], clipping in any::<bool>(), (width, height) in (1..2000u32, 1..2000u32)) {
        let mut state = State::new(Values::new(), Setup { width, height, ..PLAIN });
        change(&mut state, &[(Key::Render(152), vec![planes]), (Key::Render(136), vec![u32::from(clipping)])]);
        let made = shaded_view(&state);
        prop_assert_eq!(made.is_some(), planes == 0);
        prop_assert!(made.is_none_or(|(_, clip)| clip == clipping));
        let view = full_view(Size { width, height });
        prop_assert_eq!(state.value(Key::Viewport), Some(view.as_slice()));
    }

    /// 頂点シェーダーの出力を描くと、同じ切り取りの空間の位置と色を持つ頂点を、動かさずに固定の計算で描くのと同じ画素を塗る。
    /// 無い番号の頂点は拒む。
    #[test]
    fn shaded_vertices_paint_like_unmoved_ones(points in vec((-40i8..40, -40i8..40, 0u8..=16), 3..9), colors in vec(any::<u32>(), 9), beyond in proptest::bool::weighted(0.1)) {
        let mut state = state();
        // XYZ | DIFFUSE、光も切り取りも無し、行列は単位行列。
        change(&mut state, &[(Key::VertexShader, vec![0x42]), (Key::Render(137), vec![0])]);
        let place = |(x, y, z): (i8, i8, u8)| [f32::from(x) / 32.0, f32::from(y) / 32.0, f32::from(z) / 16.0];
        let made: Vec<Shaded> = points.iter().zip(&colors).map(|(point, color)| {
            let ([x, y, z], [blue, green, red, alpha]) = (place(*point), color.to_le_bytes().map(|byte| f32::from(byte) / 255.0));
            Shaded { position: [x, y, z, 1.0], diffuse: Some([red, green, blue, alpha]), ..Shaded::default() }
        }).collect();
        let pool: Vec<u8> = points.iter().zip(&colors).flat_map(|(point, color)| place(*point).map(f32::to_bits).into_iter().chain([*color])).flat_map(u32::to_le_bytes).collect();
        let every: Vec<u32> = (0..number(points.len())).collect();
        let triangles = number(points.len()).saturating_sub(2);
        let plain = painted_from(&scene(&state), (STRIP, triangles), (&pool, 16), &every);
        let mut order: Vec<usize> = (0..points.len()).collect();
        if beyond {
            order[0] = points.len();
        }
        let mut pixels = blank();
        let plan = Plan::new(Call { kind: STRIP, count: triangles, fvf: None }).expect("測った組").expect("描ける組");
        let drawn = plan.paint_shaded(&scene(&state), &mut target(&mut pixels), &made, &order);
        if beyond {
            prop_assert_eq!(drawn, Err(Refusal::Vertex));
        } else {
            prop_assert_eq!(drawn.map(|drawn| drawn.then_some(pixels)), plain);
        }
    }

    /// 固定の計算の変換は、行列を掛けた位置を、頂点シェーダーが切り取りの空間へ書いたのと同じ画面の位置にする。
    #[test]
    fn processing_places_like_a_shader(points in vec([-16i8..16, -16i8..16, 0i8..16], 1..6), [across, down] in [-8i8..8, -8i8..8], scale in 1u8..4, clipping: bool, (width, height) in (1..512u32, 1..512u32)) {
        let mut state = State::new(Values::new(), Setup { width, height, ..PLAIN });
        let [across, down, scale] = [f32::from(across), f32::from(down), f32::from(scale)];
        let world = [scale, 0.0, 0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, across, down, 0.0, 1.0];
        change(&mut state, &[(Key::Render(137), vec![0]), (Key::Render(136), vec![u32::from(clipping)]), (Key::Transform(256), world.map(f32::to_bits).to_vec())]);
        let (from, to) = (Layout::of(2).expect("XYZ"), Layout::of(4).expect("XYZRHW"));
        let vertices: Vec<Vec<u32>> = points.iter().map(|point| point.map(|at| f32::from(at).to_bits()).to_vec()).collect();
        let mut out = vec![0; points.len() << 2];
        prop_assert_eq!(process(&state, from).expect("測った状態").write(&vertices, to, true, &mut out), Some(()));
        let (view, clips) = shaded_view(&state).expect("測った状態");
        for (point, room) in points.iter().zip(out.as_chunks::<4>().0) {
            let [x, y, z] = point.map(f32::from);
            let mut wanted = [0; 4];
            to.write_shaded(&Shaded { position: [x * scale + across, y * scale + down, z, 1.0], ..Shaded::default() }, view, clips, &mut wanted);
            prop_assert_eq!(room.map(f32::from_bits), wanted.map(f32::from_bits));
        }
    }
}
