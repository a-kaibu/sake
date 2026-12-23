//! 装置の状態から、共通の描画 ([`crate::win::fixed3d`]) の手順を組む。

use super::device::Device;
use super::image::{Image, Place, Shape};
use super::state::{Key, STAGE_COUNT, State};
use super::texture::{Layout as Kind, Texture as Held};
use super::D3d8;
use crate::end::End;
use crate::guest::host_len;
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::fixed3d::{Address, AlphaTest, Blend, Compare, Coordinates, Cull, Depth, Fill, Filter, Fog, FogMode, Format, Haze, Layout, Light, Level, Lighting, Mips, Matrix, Output, Pipeline, PointRule, Process, Source, Space, Stage, Stencil, StencilOp, Texture, View};
use crate::win::single::narrow;

/// 段の色の演算 D3DTOP_DISABLE。
const DISABLE: u32 = 1;
/// D3DRS_LIGHTING。
const LIGHTING: u32 = 137;
/// D3DTS_PROJECTION。
const PROJECTION: u32 = 3;
/// D3DTS_WORLD。
const WORLD: u32 = 256;
/// D3DTS_TEXTURE0。
const TEXTURE0: u32 = 16;

/// どの頂点でも、画素を測った値に決まっている描画の状態 (D3DRENDERSTATETYPE と値)。
const FIXED: [(u32, u32); 1] = [
    (10, 0),  // LINEPATTERN
];
/// パレットの色 (赤・緑・青・アルファ)。
pub(super) type Colors = Vec<[u8; 4]>;

/// 装置 `device` の今のパレットの色。
///
/// # 契約
/// - 拒む: 据えていないパレットなら `None`
/// - 後: 256 の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Device) -> Option<Colors>)]
pub(super) fn colors(device: &Device) -> Option<Colors> {
    let words = device.palettes.get(&device.state.word(Key::Palette, 0))?;
    Some(words.iter().map(|word| word.to_le_bytes()).collect())
}

/// 状態 `state` で使う段の数。
///
/// # 契約
/// - 後: 色の演算が DISABLE の、初めの段の番号。無ければ全ての段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 段の番号の端は表が持つ
#[flux_rs::spec(fn(&State) -> u32)]
pub(super) fn stages_on(state: &State) -> u32 {
    (0..STAGE_COUNT).find(|stage| state.word(Key::Stage(*stage, 1), 0) == DISABLE).unwrap_or(STAGE_COUNT)
}

/// 単精度の値。
///
/// # 契約
/// - 後: 語 `key` の `at` 番目の桁を持つ値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&State, Key, usize) -> f32)]
fn real(state: &State, key: Key, at: usize) -> f32 {
    f32::from_bits(state.word(key, at))
}

/// 変換 `index` (D3DTRANSFORMSTATETYPE) の行列。
///
/// # 契約
/// - 後: 今の行列 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&State, u32) -> [f32; _])]
fn matrix(state: &State, index: u32) -> Matrix {
    std::array::from_fn(|at| real(state, Key::Transform(index), at))
}

/// 段の中身 `image` の、標本の元。
///
/// # 契約
/// - 拒む: 画素が無いか、大きさが 16 ビットに収まらなければ `None`
/// - 後: 大きさと画素 @test(sake::guests d3d8mip::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Image) -> Option<Level>)]
fn level(image: &Image) -> Option<Level<'_>> {
    let Image { shape, place, seen, .. } = image;
    let texels = match (place, seen) {
        (Place::Host(pixels), _) | (Place::Guest(_), Some(pixels)) => pixels.as_slice(),
        (Place::Guest(_), None) | (Place::Depth(_), _) => return None,
    };
    let (pitch, _) = shape.rows().ok()?;
    Some(Level { width: u16::try_from(shape.width).ok()?, height: u16::try_from(shape.height).ok()?, pitch: host_len(pitch), texels })
}

/// 段 `stage` に据えたテクスチャ `held` の標本の元。`colors` は今のパレット。
///
/// # 契約
/// - 拒む: 画素を測っていない種類・段・取り方なら `None`
/// - 後: 状態の取り方で標本するテクスチャ @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&State, u32, &Held, &[[u8; _]]) -> Option<Texture>)]
fn sampled<'a>(state: &State, stage: u32, held: &'a Held, colors: &'a [[u8; 4]]) -> Option<Texture<'a>> {
    let word = |index: u32| state.word(Key::Stage(stage, index), 0);
    if held.layout != Kind::Flat {
        return None;
    }
    let first = host_len(held.lod).min(held.images.len().saturating_sub(1));
    let mut levels = held.images.get(first..)?.iter().map(level);
    let largest = levels.next()??;
    let filter = Filter::eight(word(16), word(17), word(21));
    let mips = match word(18) {
        0 => None,
        code @ (1 | 2) => Some(Mips {
            filter: Filter::eight(word(17), word(17), word(21)),
            blends: code == 2,
            bias: real(state, Key::Stage(stage, 19), 0),
            least: narrow(f64::from(word(20))),
            last: u8::try_from(levels.len()).ok()?,
        }),
        _ => return None,
    };
    Some(Texture {
        level: largest,
        smaller: if mips.is_some() { levels.collect::<Option<Vec<_>>>()? } else { Vec::new() },
        format: Format::of(held.images.first()?.shape.format)?,
        palette: colors,
        address: [Address::of(word(13))?, Address::of(word(14))?],
        border: word(15),
        filter,
        mips: mips.map(|mips| if matches!(filter, Filter::Anisotropic(_)) { Mips { filter, ..mips } } else { mips }),
    })
}

/// 段 `stage` の座標の作り方。
///
/// # 契約
/// - 拒む: 画素を測っていない作り方なら `None`
/// - 後: 状態の作り方 @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8process::the_default_host_matches_windows)
///
/// 篩型で絞らない: 段の番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&State, u32) -> Option<Coordinates>)]
fn coordinates(state: &State, stage: u32) -> Option<Coordinates> {
    let word = |index: u32| state.word(Key::Stage(stage, index), 0);
    Coordinates::of(word(11), word(24), matrix(state, TEXTURE0.saturating_add(stage)))
}

/// 段 `stage`。使わない段は、働かない段。
///
/// # 契約
/// - 拒む: 画素を測っていない演算・引数・座標の作り方なら `None`
/// - 後: 状態の段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&State, u32, Option<Texture>) -> Option<Stage>)]
fn stage<'a>(state: &State, stage: u32, texture: Option<Texture<'a>>) -> Option<Stage<'a>> {
    let key = |index: u32| Key::Stage(stage, index);
    let word = |index: u32| state.word(key(index), 0);
    // 計算の途中の値を TEMP に置く段 (D3DTSS_RESULTARG) は測っていない。
    if word(28) != 1 {
        return None;
    }
    let bump = [7, 8, 9, 10].map(|index| real(state, key(index), 0));
    let luminance = [22, 23].map(|index| real(state, key(index), 0));
    Stage::new((word(1), [word(26), word(2), word(3)]), (word(4), [word(27), word(5), word(6)]), texture, coordinates(state, stage)?, (bump, luminance))
}

/// 段 `stage` の座標の巻く向きの印。
///
/// # 契約
/// - 後: 段の読む頂点の組の番号の D3DRS_WRAP0 からの状態 @test(sake::guests d3d8light::the_default_host_matches_windows)
///
/// 篩型で絞らない: 段の番号はどの値でも (無ければ 0)
#[flux_rs::spec(fn(&State, usize) -> u32)]
fn stage_wrap(state: &State, stage: usize) -> u32 {
    let set = u32::try_from(stage).map_or(0, |stage| state.word(Key::Stage(stage, 11), 0) & 7);
    state.word(Key::Render(128_u32.saturating_add(set)), 0)
}

/// 使わない段。
///
/// # 契約
/// - 拒む: 無い (演算 DISABLE は引数を読まない)
/// - 後: 色もアルファも変えない段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn() -> Option<Stage>)]
fn off() -> Option<Stage<'static>> {
    let words = (DISABLE, [1; 3]);
    Stage::new(words, words, None, Coordinates::of(0, 0, [0.0; 16])?, ([0.0; 4], [0.0; 2]))
}

/// 番号 `code` (D3DFOGMODE) の霧の割合の決め方。
///
/// # 契約
/// - 拒む: 0 から 3 でなければ `None`
/// - 後: 番号と、霧の濃さ・始まり・終わりの決め方 @test(sake::guests d3d8light::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&State, u32) -> Option<FogMode>)]
fn fog_mode(state: &State, code: u32) -> Option<FogMode> {
    let value = |index: u32| real(state, Key::Render(index), 0);
    Some(match code {
        0 => FogMode::Vertex,
        1 => FogMode::Exponential { density: value(38), squared: false },
        2 => FogMode::Exponential { density: value(38), squared: true },
        3 => FogMode::Linear { start: value(36), end: value(37) },
        _ => return None,
    })
}

/// 頂点の光。
///
/// # 契約
/// - 拒む: 測っていない番号があれば `None`
/// - 後: 点けた光を番号の順に持つ計算 @test(sake::guests d3d8light::the_default_host_matches_windows)
#[flux_rs::spec(fn(&State, Layout) -> Option<Lighting>)]
fn lighting(state: &State, layout: Layout) -> Option<Lighting> {
    let word = |index: u32| state.word(Key::Render(index), 0);
    let color = |at: usize| std::array::from_fn(|lane| real(state, Key::Material, at.saturating_add(lane)));
    let source = |index: u32| if word(141) == 0 { Some(Source::Material) } else { Source::of(word(index)) };
    let view = matrix(state, 2);
    let lights = state.lit().into_iter().map(|index| Light::of(&std::array::from_fn(|at| state.word(Key::Light(index), at)), &view));
    Some(Lighting {
        lights: lights.collect::<Option<_>>()?,
        colors: [(color(0), layout.held(source(145)?)), (color(8), layout.held(source(146)?)), (color(4), layout.held(source(147)?)), (color(12), layout.held(source(148)?))],
        power: real(state, Key::Material, 16),
        ambient: word(139),
        shines: word(29) != 0,
    })
}

/// 変換する頂点の空間。
///
/// # 契約
/// - 拒む: 測っていない番号があれば `None`
/// - 後: 今の行列と、光と霧 @test(sake::guests d3d8light::the_default_host_matches_windows)
#[flux_rs::spec(fn(&State, Layout) -> Option<Space>)]
fn space(state: &State, layout: Layout) -> Option<Space> {
    let word = |index: u32| state.word(Key::Render(index), 0);
    let last = match word(151) {
        0 | 255 | 256 => 0,
        count @ 1..=3 => count,
        _ => return None,
    };
    // 混ぜる重みが頂点に足りなければ、何も描かない。
    let vertex = word(140);
    Some(Space {
        worlds: (0..=last).map(|index| matrix(state, WORLD.saturating_add(index))).collect(),
        view: matrix(state, 2),
        projection: matrix(state, PROJECTION),
        local: word(142) != 0,
        unit: word(143) != 0,
        light: if word(LIGHTING) != 0 { Some(lighting(state, layout)?) } else { None },
        haze: if word(28) != 0 && vertex != 0 { Some(Haze { mode: fog_mode(state, vertex)?, range: word(48) != 0 }) } else { None },
        planes: (0..6).filter_map(|plane| if word(152) >> plane & 1 == 0 { None } else { Some(std::array::from_fn(|at| real(state, Key::Plane(plane), at))) }).collect(),
    })
}

/// 画素の試験と書き込みの状態。`depth` は深度の面があるか、`stencil` はステンシルの桁もあるか。
///
/// # 契約
/// - 拒む: 画素を測っていない番号なら `None`
/// - 後: 状態の試験と混ぜ。深度の面が無ければ深度とステンシルの試験は無い @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&State, bool, bool) -> Option<Output>)]
fn output(state: &State, depth: bool, stencil: bool) -> Option<Output> {
    let word = |index: u32| state.word(Key::Render(index), 0);
    let low = |index: u32| {
        let [low, ..] = word(index).to_le_bytes();
        low
    };
    let on = |index: u32| word(index) != 0;
    let [_, _, _, _, _, _, _, _, _, _, _, z, _, _, _, w] = matrix(state, PROJECTION);
    Some(Output {
        range: [real(state, Key::Viewport, 4), real(state, Key::Viewport, 5)],
        specular: on(29),
        fog: if on(28) { Some(Fog { mode: fog_mode(state, word(35))?, far: z != 0.0 || w != 1.0, color: word(34) }) } else { None },
        alpha: if on(15) { Some(AlphaTest { compare: Compare::of(word(25))?, reference: low(24) }) } else { None },
        depth: if depth && on(7) { Some(Depth { compare: Compare::of(word(23))?, write: on(14) }) } else { None },
        stencil: if stencil && on(52) {
            let [fail, hidden, pass] = [53, 54, 55].map(|index| StencilOp::of(word(index)));
            Some(Stencil { compare: Compare::of(word(56))?, reference: low(57), mask: low(58), write: low(59), then: [fail?, hidden?, pass?] })
        } else {
            None
        },
        blend: if on(27) { Some(Blend::eight(word(19), word(20), word(171))?) } else { None },
        lanes: word(168),
    })
}

/// 状態 `state` のビューポート。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `None`
/// - 後: 左上・大きさ・奥行の端 @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&State) -> Option<View>)]
fn view(state: &State) -> Option<View> {
    let word = |at: usize| u16::try_from(state.word(Key::Viewport, at)).ok();
    Some(View { x: word(0)?, y: word(1)?, width: word(2)?, height: word(3)?, near: real(state, Key::Viewport, 4), far: real(state, Key::Viewport, 5) })
}

/// 状態 `state` が、描画の測った組か。
///
/// # 契約
/// - 後: 決まった状態が全て測った値なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&State) -> bool)]
fn is_measured(state: &State) -> bool {
    FIXED.iter().all(|(index, value)| state.word(Key::Render(*index), 0) == *value)
}

/// 装置 `device` の状態の描画の手順。`colors` は今のパレット、`depth` は深度の面の形。
///
/// # 契約
/// - 拒む: 画素を測っていない状態かテクスチャなら `api` の `End`
/// - 後: 状態の手順 @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&D3d8, &str, &Device, Layout, &[[u8; _]], Option<Shape>) -> Result<Pipeline, End>)]
pub(super) fn pipeline<'a>(d3d: &'a D3d8, api: &'static str, device: &Device, layout: Layout, colors: &'a [[u8; 4]], depth: Option<Shape>) -> Result<Pipeline<'a>, End> {
    let state = &device.state;
    let unmeasured = || unsupported(api, D3d8Case::DrawState);
    if state.word(Key::PixelShader, 0) != 0 {
        return Err(unsupported(api, D3d8Case::DrawShader));
    }
    if !is_measured(state) {
        return Err(unmeasured());
    }
    let idle = off().ok_or_else(unmeasured)?;
    let mut stages = std::array::from_fn(|_| idle.clone());
    for (index, place) in (0..stages_on(state)).zip(&mut stages) {
        let texture = match state.word(Key::Texture(index), 0) {
            0 => None,
            texture => Some(sampled(state, index, d3d.texture(api, texture)?, colors).ok_or(unsupported(api, D3d8Case::DrawTexture))?),
        };
        *place = stage(state, index, texture).ok_or_else(unmeasured)?;
    }
    let word = |index: u32| state.word(Key::Render(index), 0);
    let value = |index: u32| real(state, Key::Render(index), 0);
    Ok(Pipeline {
        stages,
        factor: word(60),
        flat: word(9) == 1,
        cull: Cull::of(word(22)),
        wraps: std::array::from_fn(|stage| stage_wrap(state, stage)),
        fill: Fill::of(word(8)).ok_or_else(unmeasured)?,
        view: view(state).ok_or_else(unmeasured)?,
        space: space(state, layout).ok_or_else(unmeasured)?,
        points: PointRule { sprite: word(156) != 0, size: value(154), range: [value(155), value(166)], scale: (word(157) != 0).then(|| [value(158), value(159), value(160)]) },
        output: output(state, depth.is_some(), depth.is_some_and(|shape| shape.format == super::clear::D24S8)).ok_or_else(unmeasured)?,
    })
}

/// 状態 `state` の、形 `layout` の頂点を変換するもの。
///
/// # 契約
/// - 拒む: 測っていない番号があれば `None`
/// - 後: 今の行列・光・霧・ビューポート・点の大きさで変換するもの @test(sake::guests d3d8process::the_default_host_matches_windows)
#[flux_rs::spec(fn(&State, Layout) -> Option<Process>)]
pub(super) fn process(state: &State, layout: Layout) -> Option<Process> {
    let word = |index: u32| state.word(Key::Render(index), 0);
    let stages = (0..stages_on(state)).map(|stage| coordinates(state, stage)).collect::<Option<Vec<_>>>()?;
    Some(Process::new(layout, (space(state, layout)?, &stages), view(state)?, word(136) != 0, word(154)))
}
