//! 装置の状態から、共通の描画 ([`sake_raster::fixed3d`]) の手順を組む。

use super::draw::{Held, Refusal, Scene};
use crate::common::shader::{Fault, ps};
use super::state::{Key, STAGE_COUNT, State};
use super::update::Layout as Kind;
use sake_num::{Absent, Clamped, OrAbsent, host_len};
use sake_raster::fixed3d::{Address, AlphaTest, Blend, BlendCodes, Body, Compare, CoordinateCodes, Coordinates, Cull, Depth, Fill, Filter, FilterCodes, Fog, FogMode, Format, Haze, Layout, Level, Light, Lighting, Mips, Matrix, Output, Pipeline, PointRule, Process, Side, Solid, Source, Space, Stage, Stencil, StencilOp, Texture, View};
use sake_raster::single::narrow;

/// 段の色の演算 D3DTOP_DISABLE。
const DISABLE: u32 = 1;
/// D3DRS_LIGHTING。
const LIGHTING: u32 = 137;
/// D3DTS_PROJECTION。
const PROJECTION: u32 = 3;
/// D3DTS_WORLD。
const WORLD: u32 = 256;
/// D3DFMT_D24S8。
pub const D24S8: u32 = 75;
/// D3DTS_TEXTURE0。
const TEXTURE0: u32 = 16;

/// どの頂点でも、画素を測った値に決まっている描画の状態 (D3DRENDERSTATETYPE と値)。
const FIXED: [(u32, u32); 1] = [
    (10, 0),  // LINEPATTERN
];
/// 状態 `state` で使う段の数。
///
/// # 契約
/// - 後: 色の演算が DISABLE の、初めの段の番号。無ければ全ての段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[must_use]
pub fn stages_on(state: &State) -> u32 {
    (0..STAGE_COUNT).find(|stage| state.word(Key::Stage(*stage, 1), 0) == DISABLE).absent(Absent::NotFound, STAGE_COUNT)
}

/// 単精度の値。
///
/// # 契約
/// - 後: 語 `key` の `at` 番目の桁を持つ値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn real(state: &State, key: Key, at: usize) -> f32 {
    f32::from_bits(state.word(key, at))
}

/// 変換 `index` (D3DTRANSFORMSTATETYPE) の行列。
///
/// # 契約
/// - 後: 今の行列 @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn matrix(state: &State, index: u32) -> Matrix {
    std::array::from_fn(|at| real(state, Key::Transform(index), at))
}

/// 段 `stage` に据えたテクスチャ `held` の標本の元。`colors` は今のパレット。
///
/// # 契約
/// - 拒む: 画素を測っていない種類・段・取り方なら `None`
/// - 後: 状態の取り方で標本するテクスチャ @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn sampled<'a>(state: &State, stage: u32, held: &Held<'a>, colors: &'a [[u8; 4]]) -> Option<Texture<'a>> {
    let word = |index: u32| state.word(Key::Stage(stage, index), 0);
    let faces = match held.layout {
        Kind::Flat | Kind::Volume => 1,
        Kind::Cube => FACES,
    };
    let each = held.levels.len().checked_div(faces)?;
    let first = host_len(held.lod).min(each.saturating_sub(1));
    let used = |face: &[Option<Vec<Level<'a>>>]| face.get(first..)?.iter().cloned().collect::<Option<Vec<_>>>();
    let fronts = |slices: &[Vec<Level<'a>>]| {
        let mut fronts = slices.iter().map(|level| level.first().copied());
        Some(Side { level: fronts.next()??, smaller: fronts.collect::<Option<Vec<_>>>()? })
    };
    let mut faces = held.levels.chunks(each.max(1));
    let levels = used(faces.next()?)?;
    let Side { level: largest, smaller } = fronts(&levels)?;
    let body = match held.layout {
        Kind::Flat => Body::Flat,
        Kind::Cube => {
            let sides = faces.map(|face| fronts(&used(face)?)).collect::<Option<Vec<_>>>()?;
            Body::Cube(Box::new(<[Side<'a>; 5]>::try_from(sides).ok()?))
        }
        Kind::Volume => Body::Volume(Solid { levels, address: Address::of(word(25))? }),
    };
    let filter = Filter::eight(FilterCodes { mag: word(16), min: word(17), most: word(21) });
    let mips = match word(18) {
        0 => None,
        code @ (1 | 2) => Some(Mips {
            filter: Filter::eight(FilterCodes { mag: word(17), min: word(17), most: word(21) }),
            blends: code == 2,
            bias: real(state, Key::Stage(stage, 19), 0),
            least: narrow(f64::from(word(20))),
            last: u8::try_from(smaller.len()).ok()?,
        }),
        _ => return None,
    };
    Some(Texture {
        level: largest,
        smaller: if mips.is_some() { smaller } else { Vec::new() },
        format: Format::of(held.format)?,
        palette: colors,
        // 立方体は D3DTSS_ADDRESSU・V を読まず、面の端で止める (D3D8.CUBE.EDGE)。
        address: if matches!(body, Body::Cube(_)) { [Address::Clamp; 2] } else { [Address::of(word(13))?, Address::of(word(14))?] },
        border: word(15),
        filter,
        mips: mips.map(|mips| if matches!(filter, Filter::Anisotropic(_)) { Mips { filter, ..mips } } else { mips }),
        body,
    })
}

/// 段 `stage` の立方体か体積の標本の取り方が、測っていないものか。
///
/// # 契約
/// - 後: 座標を法線か位置から作るか、前の段が凹凸の演算か、段の標本の取り方が異方性か、立方体で小さい段を線形で混ぜるか、体積の形式を測っていなければ真 @test(sake::guests d3d8cube::the_default_host_matches_windows) @test(sake::guests d3d8volume::the_default_host_matches_windows)
fn is_unmeasured_shape(state: &State, stage: u32, held: &Held<'_>) -> bool {
    let word = |stage: u32, index: u32| state.word(Key::Stage(stage, index), 0);
    let bumped = stage.checked_sub(1).is_some_and(|before| matches!(word(before, 1), 22 | 23));
    // 座標の作り方は、頂点の座標 (0) と反射の向き (3) だけを測った。
    let generated = matches!(word(stage, 11) >> 16, 1 | 2);
    bumped || generated || word(stage, 16) == 3 || word(stage, 17) == 3 || held.layout == Kind::Cube && word(stage, 18) == 2 || held.layout == Kind::Volume && !SOLID_FORMATS.contains(&held.format)
}

/// 画素を測った体積テクスチャの形式 (D3DFORMAT): A8R8G8B8、X8R8G8B8、R5G6B5、A1R5G5B5、A4R4G4B4、L8、A8L8。
const SOLID_FORMATS: [u32; 7] = [21, 22, 23, 25, 26, 50, 51];
/// 立方体の面の数。
const FACES: usize = 6;

/// 段 `stage` の座標の作り方。
///
/// # 契約
/// - 拒む: 画素を測っていない作り方なら `None`
/// - 後: 状態の作り方 @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8process::the_default_host_matches_windows)
fn coordinates(state: &State, stage: u32) -> Option<Coordinates> {
    let word = |index: u32| state.word(Key::Stage(stage, index), 0);
    Coordinates::of(CoordinateCodes { index: word(11), flags: word(24) }, matrix(state, TEXTURE0.saturating_add(stage)))
}

/// 段 `stage` の凹凸の行列と、明るさの倍率とずれ。
///
/// # 契約
/// - 後: D3DTSS_BUMPENVMAT00 からと D3DTSS_BUMPENVLSCALE からの値 @test(sake::guests d3d8psdep::the_default_host_matches_windows)
fn relief(state: &State, stage: u32) -> ([f32; 4], [f32; 2]) {
    let held = |index: u32| real(state, Key::Stage(stage, index), 0);
    ([7, 8, 9, 10].map(held), [22, 23].map(held))
}

/// 段 `stage`。使わない段は、働かない段。
///
/// # 契約
/// - 拒む: 画素を測っていない演算・引数・座標の作り方なら `None`
/// - 後: 状態の段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn stage<'a>(state: &State, stage: u32, texture: Option<Texture<'a>>) -> Option<Stage<'a>> {
    let key = |index: u32| Key::Stage(stage, index);
    let word = |index: u32| state.word(key(index), 0);
    let (bump, luminance) = relief(state, stage);
    Stage::new((word(1), [word(26), word(2), word(3)]), (word(4), [word(27), word(5), word(6)]), texture, coordinates(state, stage)?, (bump, luminance))?.writing(word(28))
}

/// 段 `stage` の座標の巻く向きの印。
///
/// # 契約
/// - 後: 段の読む頂点の組の番号の D3DRS_WRAP0 からの状態 @test(sake::guests d3d8light::the_default_host_matches_windows)
fn stage_wrap(state: &State, stage: usize) -> u32 {
    let set = state.word(Key::Stage(u32::clamped(stage), 11), 0) & 7;
    state.word(Key::Render(128_u32.saturating_add(set)), 0)
}

/// 使わない段。
///
/// # 契約
/// - 拒む: 無い (演算 DISABLE は引数を読まない)
/// - 後: 色もアルファも変えない段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn off() -> Option<Stage<'static>> {
    let words = (DISABLE, [1; 3]);
    Stage::new(words, words, None, Coordinates::of(CoordinateCodes { index: 0, flags: 0 }, [0.0; 16])?, ([0.0; 4], [0.0; 2]))
}

/// 番号 `code` (D3DFOGMODE) の霧の割合の決め方。
///
/// # 契約
/// - 拒む: 0 から 3 でなければ `None`
/// - 後: 番号と、霧の濃さ・始まり・終わりの決め方 @test(sake::guests d3d8light::the_default_host_matches_windows)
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

/// 頂点シェーダーの出力を描くときの空間。位置は切り取りの空間の値なので、行列は面を作るときだけに使う。
///
/// # 契約
/// - 拒む: 切り取りの面が有効 (頂点シェーダーでは測っていない) なら `None`
/// - 後: 光も霧の計算も面も無い空間 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
fn unmoved(state: &State) -> Option<Space> {
    (state.word(Key::Render(152), 0) == 0).then(|| Space { worlds: Vec::new(), view: matrix(state, 2), projection: matrix(state, PROJECTION), local: false, unit: false, light: None, haze: None, planes: Vec::new() })
}

/// 画素の試験と書き込みの状態。`depth` は深度の面があるか、`stencil` はステンシルの桁もあるか。
///
/// # 契約
/// - 拒む: 画素を測っていない番号なら `None`
/// - 後: 状態の試験と混ぜ。深度の面が無ければ深度とステンシルの試験は無い @test(sake::guests d3d8scene::the_default_host_matches_windows)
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
        blend: if on(27) { Some(Blend::eight(BlendCodes { source: word(19), target: word(20), mix: word(171) })?) } else { None },
        lanes: word(168),
    })
}

/// 状態 `state` のビューポート。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `None`
/// - 後: 左上・大きさ・奥行の端 @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn view(state: &State) -> Option<View> {
    let word = |at: usize| u16::try_from(state.word(Key::Viewport, at)).ok();
    Some(View { x: word(0)?, y: word(1)?, width: word(2)?, height: word(3)?, near: real(state, Key::Viewport, 4), far: real(state, Key::Viewport, 5) })
}

/// 状態 `state` が、描画の測った組か。
///
/// # 契約
/// - 後: 決まった状態が全て測った値なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn is_measured(state: &State) -> bool {
    FIXED.iter().all(|(index, value)| state.word(Key::Render(*index), 0) == *value)
}

/// 場面 `scene` の描画の手順。`colors` は今のパレット。
///
/// # 契約
/// - 拒む: 画素を測っていない状態かテクスチャなら、その訳
/// - 後: 状態の手順 @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn pipeline<'a>(scene: &Scene<'a>, layout: Option<Layout>, colors: &'a [[u8; 4]]) -> Result<Pipeline<'a>, Refusal> {
    let state = scene.state;
    let shader = match scene.shader {
        Some(words) => {
            let program = match ps::parse(words) {
                Ok(program) => program,
                Err(Fault::Invalid | Fault::Unmeasured) => return Err(Refusal::Shader),
            };
            let constants = std::array::from_fn(|index| std::array::from_fn(|lane| real(state, Key::PixelConstant(u32::clamped(index)), lane)));
            Some((program, constants))
        }
        None => None,
    };
    if !is_measured(state) {
        return Err(Refusal::State);
    }
    let idle = off().ok_or(Refusal::State)?;
    let mut stages = std::array::from_fn(|_| idle.clone());
    // 画素シェーダーは段の演算を読まず、どの段のテクスチャも標本する。
    let used = if shader.is_some() { STAGE_COUNT } else { stages_on(state) };
    for (index, place) in (0..used).zip(&mut stages) {
        let texture = match scene.textures.get(host_len(index)) {
            // 立方体の標本で測っていないもの: 画素シェーダー、法線と位置から作る座標、凹凸の段の次、異方性、小さい段の線形の混ぜ、成分で割る座標。
            Some(Some(held)) if held.layout != Kind::Flat && is_unmeasured_shape(state, index, held) => return Err(Refusal::Texture),
            Some(Some(held)) if held.layout != Kind::Flat && shader.is_some() => return Err(Refusal::Texture),
            Some(Some(held)) if held.layout != Kind::Flat && coordinates(state, index).ok_or(Refusal::State)?.is_projected() => return Err(Refusal::State),
            Some(Some(held)) => Some(sampled(state, index, held, colors).ok_or(Refusal::Texture)?),
            Some(None) | None => None,
        };
        *place = match shader {
            Some(_) => idle.clone().sampled(texture, coordinates(state, index).ok_or(Refusal::State)?, relief(state, index)),
            None => stage(state, index, texture).ok_or(Refusal::State)?,
        };
    }
    let word = |index: u32| state.word(Key::Render(index), 0);
    let value = |index: u32| real(state, Key::Render(index), 0);
    let mut output = output(state, scene.depth.is_some(), scene.depth == Some(D24S8)).ok_or(Refusal::State)?;
    // 画素シェーダーの画素には、D3DRS_SPECULARENABLE でも反射の色を足さない。
    output.specular &= shader.is_none();
    Ok(Pipeline {
        stages,
        factor: word(60),
        shader,
        flat: word(9) == 1,
        cull: Cull::of(word(22)),
        wraps: std::array::from_fn(|stage| stage_wrap(state, stage)),
        fill: Fill::of(word(8)).ok_or(Refusal::State)?,
        view: view(state).ok_or(Refusal::State)?,
        space: match layout {
            Some(layout) => space(state, layout),
            None => unmoved(state),
        }
        .ok_or(Refusal::State)?,
        points: PointRule { sprite: word(156) != 0, size: value(154), range: [value(155), value(166)], scale: (word(157) != 0).then(|| [value(158), value(159), value(160)]) },
        output,
    })
}

/// 頂点シェーダーの出力を変換するときのビューポートと D3DRS_CLIPPING。
///
/// # 契約
/// - 拒む: ビューポートが 16 ビットに収まらないか、切り取りの面が有効 (頂点シェーダーでは測っていない) なら `None`
/// - 後: 今のビューポートと D3DRS_CLIPPING @test(sake::guests d3d8vsout::the_default_host_matches_windows)
#[must_use]
pub fn shaded_view(state: &State) -> Option<(View, bool)> {
    let word = |index: u32| state.word(Key::Render(index), 0);
    (word(152) == 0).then(|| view(state)).flatten().map(|view| (view, word(136) != 0))
}

/// 状態 `state` の、形 `layout` の頂点を変換するもの。
///
/// # 契約
/// - 拒む: 測っていない番号があれば `None`
/// - 後: 今の行列・光・霧・ビューポート・点の大きさで変換するもの @test(sake::guests d3d8process::the_default_host_matches_windows)
#[must_use]
pub fn process(state: &State, layout: Layout) -> Option<Process> {
    let word = |index: u32| state.word(Key::Render(index), 0);
    let stages = (0..stages_on(state)).map(|stage| coordinates(state, stage)).collect::<Option<Vec<_>>>()?;
    Some(Process::new(layout, (space(state, layout)?, &stages), view(state)?, word(136) != 0, word(154)))
}
