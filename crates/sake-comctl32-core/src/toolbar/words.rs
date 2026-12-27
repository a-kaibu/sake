//! 帯の手続きが読み書きする値: 様式の足し方、TBBUTTON、CreateToolbarEx の引数。

use super::{BUTTON_BYTES, Button, DIVIDER, HINST_COMMCTRL, WS_VISIBLE};
use sake_geom::Rect;

/// 作成で帯の様式を足すときの三つの様式。
#[derive(Clone, Copy, Debug)]
pub struct Styles {
    /// 窓の今の様式。
    pub window: u32,
    /// 帯の様式 ([`style`] の答え)。
    pub own: u32,
    /// CREATESTRUCT の様式。
    pub created: u32,
}

/// 窓の様式に、帯の様式の足すビットを足した様式。WS_VISIBLE は足さない。
///
/// # 契約
/// - 後: `window` と、`own` のうち `created` に無いビット (WS_VISIBLE を除く) の和 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn added(styles: Styles) -> u32 {
    styles.window | styles.own & !(styles.created | WS_VISIBLE)
}

/// TB_GETSTYLE の覚える様式: [`added`] の窓の様式に、作成の様式の WS_VISIBLE を加えたもの (作成の途中の窓の様式には
/// まだ無い)。
///
/// # 契約
/// - 後: [`added`] と `created` の WS_VISIBLE の和 @test(the_told_style_keeps_the_created_visibility)
#[must_use]
pub const fn told(styles: Styles) -> u32 {
    added(styles) | styles.created & WS_VISIBLE
}

/// TB_ADDBUTTONSW の配列の一つの場所。
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// 配列の番地。
    pub list: u32,
    /// 何番目か。
    pub index: u32,
}

/// その TBBUTTON の番地 (32 ビットで回る)。
///
/// # 契約
/// - 後: `list` + `index` × 20 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn button_at(slot: Slot) -> u32 {
    slot.index.wrapping_mul(BUTTON_BYTES).wrapping_add(slot.list)
}

/// TBBUTTON の 5 語を [`Button`] の欄にしたもの (iString は文字の番地のまま)。
#[derive(Clone, Debug)]
pub struct Read {
    /// 文字の無いボタン。
    pub button: Button,
    /// iString。
    pub string: u32,
}

/// TBBUTTON の 5 語を読む。
///
/// # 契約
/// - 後: 欄の順の値 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn read(words: &[u32; 5]) -> Read {
    let [bitmap, command, flags, data, string] = *words;
    let [state, style, ..] = flags.to_le_bytes();
    Read { button: Button { bitmap: bitmap.cast_signed(), command, state, style, data, label: None }, string }
}

/// WM_NCCALCSIZE の長方形の上を仕切り線の分だけ下げた長方形 (32 ビットで回る)。
///
/// # 契約
/// - 後: 上に [`DIVIDER`] を足した長方形 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn framed(mut rect: Rect<u32>) -> Rect<u32> {
    rect.top = rect.top.wrapping_add(DIVIDER.cast_unsigned());
    rect
}

/// CreateToolbarEx の、測った形の引数。
#[derive(Clone, Copy, Debug)]
pub struct Request {
    /// hBMInst。
    pub instance: u32,
    /// wBMID。
    pub bitmap: u32,
    /// uStructSize。
    pub size: u32,
    /// dxButton・dyButton・dxBitmap・dyBitmap がすべて 0 か。
    pub default_sizes: bool,
}

/// 作れる CreateToolbarEx の引数なら、その Windows の画像の番号。
///
/// # 契約
/// - 拒む: HINST_COMMCTRL の IDB_STD_SMALL_COLOR (0) と IDB_VIEW_SMALL_COLOR (4)、大きさ 0、uStructSize 20 の他は `None`
/// - 後: 画像の番号 @test(sake::guests toolbarex::the_default_host_matches_windows)
#[must_use]
pub fn system_images(request: &Request) -> Option<u32> {
    let known = request.instance == HINST_COMMCTRL && matches!(request.bitmap, 0 | 4);
    (known && request.size == BUTTON_BYTES && request.default_sizes).then_some(request.bitmap)
}

/// TB_GETBUTTON が書く TBBUTTON の 5 語 (文字の番地は 0)。
///
/// # 契約
/// - 拒む: 文字のあるボタンは `None` (実機の iString の値を測っていない)
/// - 後: 欄の順の語 @test(sake::guests toolbarex::the_default_host_matches_windows)
#[must_use]
pub fn words(button: &Button) -> Option<[u32; 5]> {
    button.label.is_none().then_some([button.bitmap.cast_unsigned(), button.command, u32::from_le_bytes([button.state, button.style, 0, 0]), button.data, 0])
}
