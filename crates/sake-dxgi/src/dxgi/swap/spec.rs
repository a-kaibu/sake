//! 鎖の説明の確かめ方と言い換え。状態を持たない計算だけ。
//!
//! 実機 (guest/dxgilegacy.golden・d3d11swap.golden): 古い形の DXGI_SWAP_CHAIN_DESC は DXGI_SWAP_CHAIN_DESC1 と全画面の説明に
//! 言い換えて持ち、GetDesc1 の透けの扱いは DXGI_ALPHA_MODE_IGNORE になる。裏の面の結び先は使い道の語で決まる。

use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET, BIND_UNORDERED};

use super::{Flaw, MOST_BUFFERS, order};
use crate::dxgi::cases::DxgiCase;
use crate::dxgi::{E_INVALIDARG, INVALID_CALL};

/// DXGI_USAGE_SHADER_INPUT。
pub(crate) const USE_SHADER: u32 = 0x10;
/// DXGI_USAGE_RENDER_TARGET_OUTPUT。
pub(crate) const USE_TARGET: u32 = 0x20;
/// DXGI_USAGE_SHARED。
pub(crate) const USE_SHARED: u32 = 0x80;
/// DXGI_USAGE_UNORDERED_ACCESS。
pub(crate) const USE_UNORDERED: u32 = 0x400;
/// DXGI_ALPHA_MODE_UNSPECIFIED (CreateSwapChainForHwnd の説明の値)。
pub(crate) const ALPHA_UNSPECIFIED: u32 = 0;
/// DXGI_ALPHA_MODE_IGNORE (古い形の説明の鎖の値)。
pub(crate) const ALPHA_IGNORE: u32 = 3;
/// DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH。
pub(crate) const MODE_SWITCH: u32 = 2;

/// 使い道の語で決まる、D3D11_BIND_FLAG。共有の印は結び先を足さない。
///
/// # 契約
/// - 後: シェーダの入力・描く先・順番の無いアクセスの結び先の和 @test(sake::guests dxgilegacy::the_default_host_matches_windows)
pub(crate) const fn usage_bind(usage: u32) -> u32 {
    let shader = if usage & USE_SHADER == 0 { 0 } else { BIND_SHADER };
    let target = if usage & USE_TARGET == 0 { 0 } else { BIND_TARGET };
    let unordered = if usage & USE_UNORDERED == 0 { 0 } else { BIND_UNORDERED };
    shader | target | unordered
}

/// 古い形の説明の鎖。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Legacy {
    /// 出す先のウィンドウの番号。
    pub(crate) window: u32,
    /// DXGI_SWAP_CHAIN_DESC1 の語。
    pub(crate) desc: [u32; 12],
    /// DXGI_SWAP_CHAIN_FULLSCREEN_DESC の語。
    pub(crate) full: [u32; 5],
}

/// DXGI_SWAP_CHAIN_DESC の 15 語 (幅、高さ、刷新の速さ二つ、形、走査、伸ばし方、標本二つ、使い道、数、窓、窓の中、出し方、旗) の言い換え。
///
/// # 契約
/// - 後: 寸法・形・標本・使い道・数・出し方・旗は DESC1 へ、刷新の速さ・走査・伸ばし方・窓の中は全画面の説明へ @test(sake::guests dxgilegacy::the_default_host_matches_windows)
pub(crate) const fn legacy(words: [u32; 15]) -> Legacy {
    let [width, height, numerator, denominator, format, lines, stretching, samples, quality, usage, buffers, window, windowed, effect, flags] = words;
    let desc = [width, height, format, 0, samples, quality, usage, buffers, 0, effect, ALPHA_IGNORE, flags];
    Legacy { window, desc, full: [numerator, denominator, lines, stretching, windowed] }
}

/// 出し方が、裏の面を順に入れ替える出し方か (DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL・FLIP_DISCARD)。
///
/// # 契約
/// - 後: 3 か 4 なら真 @test(sake::guests dxgilegacy::the_default_host_matches_windows)
pub(crate) const fn flips(effect: u32) -> bool {
    matches!(effect, 3 | 4)
}

/// 鎖の寸法。0 の幅はウィンドウの中の寸法 `client` に、両方とも置き換える。
///
/// # 契約
/// - 拒む: 高さだけが 0 か、置き換えた寸法が 0 なら `None`
/// - 後: 幅と高さ @test(sake::guests dxgilegacy::the_default_host_matches_windows)
pub(crate) const fn sized([width, height]: [u32; 2], client: [u32; 2]) -> Option<[u32; 2]> {
    let size = if width == 0 { client } else { [width, height] };
    if size[0] == 0 || size[1] == 0 { None } else { Some(size) }
}

/// 鎖の説明 (DXGI_SWAP_CHAIN_DESC1 の語) を確かめる。`alpha` は作り方の決める透けの扱い。
///
/// # 契約
/// - 拒む: 実機の拒む説明はその答え、測っていない組は `Unmeasured`
/// - 後: 出し方が 0・1・3・4 で、標本が 1 か 4、裏の面が 1 から 16 の説明 @test(sake::guests dxgilegacy::the_default_host_matches_windows) @kani(dxgi_chain_descriptions)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
pub(crate) fn check(desc: [u32; 12], alpha: u32) -> Result<(), Flaw> {
    let [_, height, format, stereo, samples, quality, usage, buffers, scaling, effect, blend, flags] = desc;
    match (effect, scaling) {
        (0 | 1, 0) => {}
        (2, _) | (0, 1) => return Err(Flaw::Early(INVALID_CALL)),
        (3, _) if buffers < 2 => return Err(Flaw::Early(INVALID_CALL)),
        (3 | 4, 0) if buffers >= 2 && samples == 1 => {}
        _ => return Err(Flaw::Unmeasured(DxgiCase::ChainDesc)),
    }
    let known = USE_SHADER | USE_TARGET | USE_SHARED | USE_UNORDERED;
    if stereo != 0 || quality != 0 || usage & !known != 0 || blend != alpha || flags & !MODE_SWITCH != 0 || !matches!(samples, 0 | 1 | 4) {
        return Err(Flaw::Unmeasured(DxgiCase::ChainDesc));
    }
    if samples == 0 {
        return Err(Flaw::Late(E_INVALIDARG));
    }
    if buffers == 0 || buffers > MOST_BUFFERS {
        return Err(Flaw::Late(INVALID_CALL));
    }
    order(format)?;
    if height == 0 && desc[0] != 0 { Err(Flaw::Unmeasured(DxgiCase::ZeroChain)) } else { Ok(()) }
}

#[cfg(test)]
mod tests;
