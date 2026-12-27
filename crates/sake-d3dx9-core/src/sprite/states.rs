//! Begin が状態ブロックに覚えさせる状態。

use super::Caps;

/// 装置の一つの状態の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// SetRenderState。
    Render(u32, u32),
    /// SetTextureStageState (段、種類、値)。
    Stage(u32, u32, u32),
    /// SetSamplerState (段 0 の種類、値)。
    Sampler(u32, u32),
    /// SetNPatchMode(0)。
    Patches,
}

/// D3DPTFILTERCAPS_MINFANISOTROPIC。
const MIN_ANISOTROPIC: u32 = 0x0000_0400;
/// D3DPTFILTERCAPS_MAGFANISOTROPIC。
const MAG_ANISOTROPIC: u32 = 0x0400_0000;
/// D3DPTFILTERCAPS_MIPFLINEAR。
const MIP_LINEAR: u32 = 0x0002_0000;
/// D3DPCMPCAPS_GREATER。
const GREATER: u32 = 0x10;

/// 描き方の状態を、置く順に。
///
/// # 契約
/// - 後: 異方性とミップの線形は能力があるときだけ使う
#[must_use]
pub fn drawing(caps: Caps) -> Vec<State> {
    use State::{Patches, Render, Sampler, Stage};
    let filter = |bit: u32| if caps.filters & bit != 0 { 3 } else { 2 };
    let mip = if caps.filters & MIP_LINEAR != 0 { 2 } else { 1 };
    let mut states = vec![Render(8, 3), Render(9, 2), Render(22, 1), Render(128, 0), Render(136, 1), Render(151, 0), Render(152, 0), Patches];
    states.extend([(167, 0), (184, 0), (194, 0), (168, 0xF), (28, 0), (48, 0), (29, 0), (52, 0), (137, 0), (145, 1)].map(|(state, value)| Render(state, value)));
    states.extend([(0, 1, 4), (0, 2, 2), (0, 3, 0), (0, 4, 4), (0, 5, 2), (0, 6, 0), (0, 11, 0), (0, 24, 0), (1, 1, 1), (1, 4, 1)].map(|(stage, kind, value)| Stage(stage, kind, value)));
    states.extend([Sampler(1, 3), Sampler(2, 3), Sampler(5, filter(MAG_ANISOTROPIC)), Sampler(6, filter(MIN_ANISOTROPIC)), Sampler(7, mip)]);
    states.extend([Sampler(8, 0), Sampler(9, 0), Sampler(10, caps.anisotropy), Sampler(11, 0)]);
    states
}

/// 透過の状態を、置く順に。
///
/// # 契約
/// - 後: アルファの検査は、より大きいの比べ方があるときだけ使う
#[must_use]
pub fn blending(caps: Caps) -> [State; 8] {
    use State::Render;
    let tested = u32::from(caps.comparisons & GREATER != 0);
    [Render(15, tested), Render(24, 0), Render(25, 5), Render(27, 1), Render(206, 0), Render(19, 5), Render(20, 6), Render(171, 1)]
}
