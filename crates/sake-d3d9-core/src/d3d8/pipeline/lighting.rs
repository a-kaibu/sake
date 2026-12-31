//! 照明と霧と、照明の計算をする座標。

use super::*;

/// 番号 `code` (D3DFOGMODE) の霧の割合の決め方。
///
/// # 契約
/// - 拒む: 0 から 3 でなければ `None`
/// - 後: 番号と、霧の濃さ・始まり・終わりの決め方 @test(sake::guests d3d8light::the_default_host_matches_windows)
pub(super) fn fog_mode(state: &State, code: u32) -> Option<FogMode> {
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
pub(super) fn space(state: &State, layout: Layout) -> Option<Space> {
    let word = |index: u32| state.word(Key::Render(index), 0);
    // D3DVBF_0WEIGHTS (256) は一つの行列を番号で選ぶ。
    let indexed = word(167) != 0 && word(151) != 0;
    let last = match word(151) {
        0 | 255 | 256 => 0,
        count @ 1..=3 => count,
        _ => return None,
    };
    // 混ぜる重みが頂点に足りなければ、何も描かない。
    let vertex = word(140);
    Some(Space {
        worlds: (0..=if indexed { MATRICES - 1 } else { last }).map(|index| matrix(state, WORLD.saturating_add(index))).collect(),
        indexed: if indexed { Some(host_len(last)) } else { None },
        view: matrix(state, 2),
        projection: matrix(state, PROJECTION),
        local: word(142) != 0,
        unit: word(143) != 0,
        light: if word(LIGHTING) != 0 { Some(lighting(state, layout)?) } else { None },
        haze: if word(28) != 0 && vertex != 0 { Some(Haze { mode: fog_mode(state, vertex)?, range: word(48) != 0 }) } else { None },
        planes: enabled_planes(state),
    })
}

/// 頂点シェーダーの出力を描くときの空間。位置は切り取りの空間の値なので、切り取りの面はその値にそのまま掛け、変換の行列は読まない。
///
/// # 契約
/// - 後: 光も霧の計算も無く、有効な切り取りの面を持つ、行列が単位行列の空間 @test(sake::guests d3d8vsclip::the_default_host_matches_windows)
pub(super) fn unmoved(state: &State) -> Space {
    // 四つおきの五番目ごとが対角。
    let same = std::array::from_fn(|at| if at % 5 == 0 { 1.0 } else { 0.0 });
    Space { worlds: Vec::new(), indexed: None, view: same, projection: same, local: false, unit: false, light: None, haze: None, planes: enabled_planes(state) }
}

/// D3DRS_CLIPPLANEENABLE の立てた面の係数。
///
/// # 契約
/// - 後: 番号の順の、立てた面 @test(sake::guests d3d8planes::the_default_host_matches_windows)
fn enabled_planes(state: &State) -> Vec<[f32; 4]> {
    let enabled = state.word(Key::Render(152), 0);
    (0..6).filter_map(|plane| if enabled >> plane & 1 == 0 { None } else { Some(std::array::from_fn(|at| real(state, Key::Plane(plane), at))) }).collect()
}
