//! Present の矩形と、大きさの違う行き先への引き伸ばし ([`crate::common::stretching`])。

mod calls;
#[cfg(test)]
mod tests;

pub use self::calls::{FromChain, FromDevice, Paint, Present, Presenter, Shown, Source as Presentable};

use crate::common::stretching::{Axis, Presented, Rounding, clip};

/// D3DSWAPEFFECT_DISCARD。
const DISCARD: u32 = 1;
/// D3DSWAPEFFECT_FLIP。
pub const FLIP: u32 = 2;

/// 矩形の引数を使える出し方 `swap` と裏の面の数 `backs` か。
///
/// # 契約
/// - 後: 写す出し方 (3 と 4) か、裏の面が一つの DISCARD なら真 @test(sake_d3d9_core::d3d8::present) @test(sake::guests d3d8flip::the_default_host_matches_windows)
#[must_use]
pub const fn takes_rects(swap: u32, backs: usize) -> bool {
    match swap {
        DISCARD => backs == 1,
        FLIP => false,
        _ => true,
    }
}

/// 裏の面の矩形 `source` を窓の矩形 `target` へ出すときの写し方。矩形は左・上・右・下で、無ければ全体。`surface` は裏の面、`client` は窓の大きさ。
///
/// # 契約
/// - 後: 窓からはみ出る分を切り、次に裏の面からはみ出る分を切る。相手の区間は切った長さの割合 (切り捨て) だけ縮む。指した矩形が空か逆向き、または
///   切るとどれかの区間が空になるなら `None` (Windows 実機は D3DERR_INVALIDCALL) @test(sake_d3d9_core::d3d8::present) @test(sake::guests d3d8flip::the_default_host_matches_windows)
#[must_use]
pub fn placed(presented: Presented) -> Option<(Axis, Axis)> {
    let (across, down) = presented.axes();
    if [across.from, down.from, across.to, down.to].iter().any(|span| span.is_empty()) {
        return None;
    }
    Some((axis(across, presented.surface.width, presented.client.width)?, axis(down, presented.surface.height, presented.client.height)?))
}

/// 空でない一本の軸を、裏の面の長さ `surface` と窓の長さ `client` に収める。
fn axis(Axis { from, to }: Axis, surface: u32, client: u32) -> Option<Axis> {
    let (to, from) = clip(to, from, i64::from(client), Rounding::Amount)?;
    let (from, to) = clip(from, to, i64::from(surface), Rounding::Amount)?;
    Some(Axis { from, to })
}
