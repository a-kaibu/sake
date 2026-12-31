//! ComboBoxEx32 の項目と、中のコンボボックスと Edit の置き方 (Windows 実機 guest/comboex.golden・comboex6.golden)。
//!
//! - 高さは、選んでいる項目の高さと 6。項目の高さは 18 で、版 6 の画像の並びの無いものだけ 15。ウィンドウはいつもこの高さになる。
//! - 中のコンボボックスはウィンドウの全体。Edit は、画像の並び (16 画素) があればその右から、開くボタンの左まで。

use sake_geom::Rect;

#[cfg(test)]
mod tests;

pub mod calls;
mod fields;
mod items;

pub use fields::{Asked, Command, Numbers, asked_of_parent, changed, edit_change, insertable, written};
pub use items::{Change, Edited, IMAGE_CALLBACK, Item, Items};

/// 記録した作成の様式 (WS_CHILD | WS_VISIBLE | WS_BORDER | CBS_DROPDOWN | CBS_AUTOHSCROLL)。
const MEASURED: u32 = 0x5080_0042;
/// WS_BORDER。
const WS_BORDER: u32 = 0x0080_0000;
/// 選んでいる項目の高さに足す、コンボボックスの枠の分。
const FRAME: i32 = 6;
/// 記録した画像の並びの画像の一辺。
pub const IMAGE: u32 = 16;
/// 画像の右の余白と画像の幅の分、Edit の左が右へ寄る。
const IMAGE_SHIFT: i32 = 20;

/// 作成の様式 `style` のウィンドウが持つ様式 (WS_BORDER を外す)。
///
/// # 契約
/// - 拒む: 記録していない様式は `None`
/// - 後: WS_BORDER を除いた様式 @test(only_the_measured_style)
#[must_use]
pub const fn style(style: u32) -> Option<u32> {
    if style == MEASURED { Some(unframed(style)) } else { None }
}

/// ウィンドウの様式 `window` から WS_BORDER を外した様式。
///
/// # 契約
/// - 後: WS_BORDER の他は変わらない @test(only_the_measured_style)
#[must_use]
pub const fn unframed(window: u32) -> u32 {
    window & !WS_BORDER
}

/// 項目の高さと Edit の置き方を決めるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Common-Controls 6 の manifest のあるプロセスのものか。
    pub version6: bool,
    /// 画像の並びがあるか。
    pub images: bool,
}

/// 選んでいる項目の高さ (CB_GETITEMHEIGHT の -1)。
///
/// # 契約
/// - 後: 版 6 の画像の並びの無いものは 15、他は 18 @test(sake::guests comboex::the_default_host_matches_windows) @test(sake::guests comboex6::the_default_host_matches_windows)
#[must_use]
pub const fn item_height(Look { version6, images }: Look) -> i32 {
    if version6 && !images { 15 } else { 18 }
}

/// ウィンドウの高さ。
///
/// # 契約
/// - 後: [`item_height`] と枠の分 @test(the_edit_stays_inside)
#[must_use]
pub const fn height(look: Look) -> i32 {
    item_height(look).saturating_add(FRAME)
}

/// 幅 `width` のコンボボックスの中の Edit の長方形 (コンボボックスのクライアント座標)。
///
/// # 契約
/// - 後: 版 5.82 は (3 か 23, 5)-(幅 - 19, 21)、版 6 は画像が無ければ (4, 3)-(幅 - 20, 18)、あれば (24, 5)-(幅 - 20, 20) @test(the_edit_stays_inside) @test(sake::guests comboex::the_default_host_matches_windows) @test(sake::guests comboex6::the_default_host_matches_windows)
#[must_use]
pub const fn edit_rect(width: i32, look: Look) -> Rect<i32> {
    let Look { version6, images } = look;
    let shift = if images { IMAGE_SHIFT } else { 0 };
    let (left, top, inset, bottom) = match (version6, images) {
        (false, _) => (3i32, 5, 19, 21),
        (true, false) => (4, 3, 20, 18),
        (true, true) => (4, 5, 20, 20),
    };
    Rect { left: left.saturating_add(shift), top, right: width.saturating_sub(inset), bottom }
}
