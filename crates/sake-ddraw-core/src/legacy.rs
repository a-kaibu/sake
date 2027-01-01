//! Direct3D 5・6 の装置のレンダーステートと光の状態の番号の表。

use crate::devices::{Edition, Rasterizer};
use crate::states::state_default;
use crate::texels::Put;

/// Direct3D 7 から在るレンダーステートの初め。Direct3D 6 までの装置では、覚えるだけで何にも効かない。
pub const LATER: usize = 136;

/// 装置を作ったときの、レンダーステート `index` の値。0 と 256 からは `None`。
///
/// Direct3D 7 と違うのは、Direct3D 7 で無くなったものと、遠近 (4)・鏡面 (29)・136 から後ろで、使わない番号は全てのビットが 1
/// (kikizake の d3d7 の rs-2・rs-3)。
#[must_use]
pub fn first_state(edition: Edition, index: usize) -> Option<u32> {
    let sixth = matches!(edition, Edition::Third);
    match index {
        0 | 256.. => None,
        LATER..256 | 13 | 50 | 51 | 58..=63 | 96..=127 => Some(0xffff_ffff),
        4 => Some(u32::from(sixth)),
        29 => Some(u32::from(!sixth)),
        12 => Some(13),
        3 | 17 | 18 | 44 | 45 | 49 => Some(1),
        21 => Some(2),
        1 | 5 | 6 | 11 | 31 | 32 | 39 | 43 | 46 => Some(0),
        2 | 7..=10 | 14..=16 | 19 | 20 | 22..=28 | 30 | 33..=38 | 40..=42 | 47 | 48 | 52..=57 | 64..=95 | 128..LATER => state_default(Rasterizer::Rgb, index),
    }
}

/// レンダーステートの書き込みが、テクスチャの段 0 の状態へ移るか。HAL の装置の TEXTUREMAPBLEND の DECALMASK (5) と
/// MODULATEMASK (6) は、覚えるだけで描き方を変えない (guest/d3d6hal.golden)。
///
/// # 契約
/// - 後: 画面の外で描くラスタライザで混ぜ方が 5 か 6 なら偽、ほかは真 @test(sake_ddraw_core::legacy::tests::only_the_hardware_masks_are_ignored)
#[must_use]
pub const fn is_followed(rasterizer: Rasterizer, Put { index, value }: Put) -> bool {
    rasterizer.draws_in_software() || index != 21 || !matches!(value, 5 | 6)
}

/// 光の状態 `index` を持つか。1 から 7 と、Direct3D 6 の COLORVERTEX (8)。
#[must_use]
pub const fn has_light_state(edition: Edition, index: usize) -> bool {
    matches!(index, 1..=7) || (index == 8 && matches!(edition, Edition::Third))
}

/// 装置を作ったときの光の状態 (番号 0 は使わない)。COLORVERTEX だけが 1。
pub const LIGHT_STATES: [u32; 9] = [0, 0, 0, 0, 0, 0, 0, 0, 1];

/// Direct3D 6 の装置の、テクスチャの段の状態 `state` の既定が Direct3D 7 と違うときの値。TEXTURETRANSFORMFLAGS (24) は
/// 全てのビットが 1 (guest/d3d6state.golden)。
#[must_use]
pub const fn stage_default_sixth(state: u32) -> Option<u32> {
    match state {
        24 => Some(0xffff_ffff),
        _ => None,
    }
}

pub mod calls;
#[cfg(test)]
mod tests;
