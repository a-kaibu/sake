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
pub(super) fn unmoved(state: &State) -> Option<Space> {
    (state.word(Key::Render(152), 0) == 0).then(|| Space { worlds: Vec::new(), view: matrix(state, 2), projection: matrix(state, PROJECTION), local: false, unit: false, light: None, haze: None, planes: Vec::new() })
}
