//! レンダーステートの番号と値を、ラスタライザの型の設定に直す。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::fixed3d::Compare;
use sake_raster::soft3d::output::{AlphaTest, Blend, Factor};
use sake_raster::soft3d::paint::{Fill, Fog, FogTable, Shading};

use crate::devices::Rasterizer;

/// 描画先との混ぜ。レンダーステート 27 (有効か)・19 (元の因子)・20 (描画先の因子)。
///
/// BOTHSRCALPHA (12)・BOTHINVSRCALPHA (13) を元に据えると描画先の因子は据えた値に関わらず連動する (実機: d3d7blend.golden の bothsrc)。
/// 列挙の外の因子は既定 (元は ONE、描画先は ZERO) になる (kikizake D3D7.STATES.OTHER)。
#[must_use]
pub fn blend_of(states: &[u32]) -> Option<Blend> {
    let state = |index: usize| states.get(index).copied();
    if state(27).is_none_or(|enabled| enabled == 0) {
        return None;
    }
    let factor = |code: Option<u32>, fallback: Factor| code.and_then(Factor::of).absent(Absent::NotFound, fallback);
    Some(match state(19) {
        Some(12) => Blend { source: Factor::SourceAlpha, target: Factor::InverseSourceAlpha },
        Some(13) => Blend { source: Factor::InverseSourceAlpha, target: Factor::SourceAlpha },
        source => Blend { source: factor(source, Factor::One), target: factor(state(20), Factor::Zero) },
    })
}

/// アルファテスト。レンダーステート 15 (有効か)・25 (比較)・24 (参照)。比較が列挙の外なら試さない。
#[must_use]
pub fn alpha_test_of(states: &[u32]) -> Option<AlphaTest> {
    let state = |index: usize| states.get(index).copied();
    if state(15).is_none_or(|enabled| enabled == 0) {
        return None;
    }
    let compare = Compare::of(state(25)?)?;
    Some(AlphaTest { compare, reference: state(24)? })
}

/// 霧。レンダーステート 28 (有効か)・35 (表の様式)・34 (色)・36 (始め)・37 (終わり)・38 (濃さ)。
#[must_use]
pub fn fog_of(states: &[u32]) -> Option<Fog> {
    let state = |index: usize, fallback: u32| states.get(index).copied().absent(Absent::PastEnd, fallback);
    if state(28, 0) == 0 {
        return None;
    }
    let single = |index: usize, fallback: f32| f32::from_bits(state(index, fallback.to_bits()));
    let table = match state(35, 0) {
        0 => FogTable::Vertex,
        1 => FogTable::Exponential { density: single(38, 1.0) },
        2 => FogTable::Squared { density: single(38, 1.0) },
        3 => FogTable::Linear { start: single(36, 0.0), end: single(37, 1.0) },
        _ => FogTable::Clear,
    };
    Some(Fog { table, color: state(34, 0) })
}

/// 塗り方。レンダーステート 8。
#[must_use]
pub fn fill_of(states: &[u32]) -> Fill {
    match states.get(8) {
        Some(1) => Fill::Points,
        Some(2) => Fill::Edges,
        _ => Fill::Solid,
    }
}

/// ディザ (レンダーステート 26) と鏡面 (29)。
#[must_use]
pub fn shading_of(states: &[u32]) -> Shading {
    let set = |index: usize| states.get(index).is_some_and(|value| *value != 0);
    Shading { dither: set(26), specular: set(29) }
}

/// 深度の比較 (レンダーステート 23)。列挙の外の比較は既定の LESSEQUAL (kikizake D3D7.STATES.OTHER)。
#[must_use]
pub fn depth_compare_of(states: &[u32]) -> Compare {
    states.get(23).copied().and_then(Compare::of).absent(Absent::NotFound, Compare::LessEqual)
}

#[cfg(test)]
mod tests;
mod defaults;

pub use defaults::state_default;
