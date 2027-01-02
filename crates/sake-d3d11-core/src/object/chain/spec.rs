//! 鎖の説明の確かめ方と言い換え。状態を持たない計算だけ。
//!
//! 実機 (guest/dxgilegacy.golden・d3d11swap.golden): 古い形の DXGI_SWAP_CHAIN_DESC は DXGI_SWAP_CHAIN_DESC1 と全画面の説明に
//! 言い換えて持ち、GetDesc1 の透けの扱いは DXGI_ALPHA_MODE_IGNORE になる。裏の面の結び先は使い道の語で決まる。

use sake_raster::shown::Order;

use super::{E_INVALIDARG, INVALID_CALL};
use crate::cases::D3d11CoreCase;
use crate::describe::{USE_SHADER, USE_SHARED, USE_TARGET, USE_UNORDERED};
use crate::formats::support;

/// D3D11_FORMAT_SUPPORT_DISPLAY。
pub(super) const DISPLAY: u32 = 0x8_0000;
/// 裏の面の数の上限 (DXGI_MAX_SWAP_CHAIN_BUFFERS)。
pub(super) const MOST_BUFFERS: u32 = 16;

/// 鎖の説明の誤り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    /// 作り始める前に拒む (最後のエラーは変えない)。
    Early(u32),
    /// 作りかけて拒む (最後のエラーは ERROR_FILE_NOT_FOUND)。
    Late(u32),
    /// 測っていない組。
    Unmeasured(D3d11CoreCase),
}

/// 裏の面の形 `format` の画素の並び。
///
/// # 契約
/// - 拒む: 画面へ出せない形は E_INVALIDARG、画素が 8 ビットずつの 4 つでない形は `Unmeasured`
/// - 後: 形の並び @test(sake_d3d11_core::object::chain::spec::tests::accepted_descriptions_have_sound_words) @kani(dxgi_chain_formats)
///
/// # Errors
///
/// 上の拒む場合。
pub fn order(format: u32) -> Result<Order, Flaw> {
    if support(format) & DISPLAY == 0 {
        return Err(Flaw::Late(E_INVALIDARG));
    }
    match format {
        0x1C | 0x1D => Ok(Order::Rgba),
        0x57 | 0x5B => Ok(Order::Bgra),
        _ => Err(Flaw::Unmeasured(D3d11CoreCase::ChainFormat)),
    }
}

/// DXGI_ALPHA_MODE_UNSPECIFIED (CreateSwapChainForHwnd の説明の値)。
pub const ALPHA_UNSPECIFIED: u32 = 0;
/// DXGI_ALPHA_MODE_IGNORE (古い形の説明の鎖の値)。
pub const ALPHA_IGNORE: u32 = 3;
/// DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH。
pub const MODE_SWITCH: u32 = 2;
/// DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING。順に入れ替える出し方の鎖だけが持てる。
pub const ALLOW_TEARING: u32 = 0x800;

/// 古い形の説明の鎖。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Legacy {
    /// 出す先のウィンドウの番号。
    pub window: u32,
    /// DXGI_SWAP_CHAIN_DESC1 の語。
    pub desc: [u32; 12],
    /// DXGI_SWAP_CHAIN_FULLSCREEN_DESC の語。
    pub full: [u32; 5],
}

/// DXGI_SWAP_CHAIN_DESC の 15 語 (幅、高さ、刷新の速さ二つ、形、走査、伸ばし方、標本二つ、使い道、数、窓、窓の中、出し方、旗) の言い換え。
///
/// # 契約
/// - 後: 寸法・形・標本・使い道・数・出し方・旗は DESC1 へ、刷新の速さ・走査・伸ばし方・窓の中は全画面の説明へ @test(sake_d3d11_core::object::chain::spec::tests::the_legacy_words_move_into_the_two_descriptions)
#[must_use]
pub const fn legacy(words: [u32; 15]) -> Legacy {
    let [width, height, numerator, denominator, format, lines, stretching, samples, quality, usage, buffers, window, windowed, effect, flags] = words;
    let desc = [width, height, format, 0, samples, quality, usage, buffers, 0, effect, ALPHA_IGNORE, flags];
    Legacy { window, desc, full: [numerator, denominator, lines, stretching, windowed] }
}

/// 出し方が、裏の面を順に入れ替える出し方か (DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL・FLIP_DISCARD)。
///
/// # 契約
/// - 後: 3 か 4 なら真 @test(sake_d3d11_core::object::chain::spec::tests::accepted_descriptions_have_sound_words)
#[must_use]
pub const fn flips(effect: u32) -> bool {
    matches!(effect, 3 | 4)
}

/// 鎖の寸法。0 の幅はウィンドウの中の寸法 `client` に、両方とも置き換える。
///
/// # 契約
/// - 拒む: 高さだけが 0 か、置き換えた寸法が 0 なら `None`
/// - 後: 幅と高さ @test(sake_d3d11_core::object::chain::spec::tests::a_zero_width_takes_the_client_size)
#[must_use]
pub(super) const fn sized([width, height]: [u32; 2], client: [u32; 2]) -> Option<[u32; 2]> {
    let size = if width == 0 { client } else { [width, height] };
    if size[0] == 0 || size[1] == 0 { None } else { Some(size) }
}

/// 鎖の説明 (DXGI_SWAP_CHAIN_DESC1 の語) を確かめる。`alpha` は作り方の決める透けの扱い。
///
/// # 契約
/// - 拒む: 実機の拒む説明はその答え、測っていない組は `Unmeasured`
/// - 後: 出し方が 0・1・3・4 で、標本が 1 か 4、裏の面が 1 から 16 の説明 @test(sake_d3d11_core::object::chain::spec::tests::accepted_descriptions_have_sound_words) @kani(dxgi_chain_descriptions)
pub fn check(desc: [u32; 12], alpha: u32) -> Result<(), Flaw> {
    let [_, height, format, stereo, samples, quality, usage, buffers, scaling, effect, blend, flags] = desc;
    match (effect, scaling) {
        (0 | 1, 0) => {}
        (2, _) | (0, 1) => return Err(Flaw::Early(INVALID_CALL)),
        (3, _) if buffers < 2 => return Err(Flaw::Early(INVALID_CALL)),
        (3 | 4, 0) if buffers >= 2 && samples == 1 => {}
        _ => return Err(Flaw::Unmeasured(D3d11CoreCase::ChainDesc)),
    }
    if flags & ALLOW_TEARING != 0 && !flips(effect) {
        return Err(Flaw::Early(INVALID_CALL));
    }
    let known = USE_SHADER | USE_TARGET | USE_SHARED | USE_UNORDERED;
    if stereo != 0 || quality != 0 || usage & !known != 0 || blend != alpha || flags & !(MODE_SWITCH | ALLOW_TEARING) != 0 || !matches!(samples, 0 | 1 | 4) {
        return Err(Flaw::Unmeasured(D3d11CoreCase::ChainDesc));
    }
    if samples == 0 {
        return Err(Flaw::Late(E_INVALIDARG));
    }
    if buffers == 0 || buffers > MOST_BUFFERS {
        return Err(Flaw::Late(INVALID_CALL));
    }
    order(format)?;
    if height == 0 && desc[0] != 0 { Err(Flaw::Unmeasured(D3d11CoreCase::ZeroChain)) } else { Ok(()) }
}

#[cfg(test)]
mod tests;
