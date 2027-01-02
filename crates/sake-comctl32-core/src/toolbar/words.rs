//! 帯の手続きが読み書きする値: 様式の足し方、TBBUTTON、CreateToolbarEx の引数。

use super::{BUTTON_BYTES, Button, DIVIDER, HINST_COMMCTRL, WS_VISIBLE};
use sake_geom::Rect;
use sake_winapi::word::Word;

/// x64 の TBBUTTON の大きさ。
const WIDE_BUTTON_BYTES: u32 = 32;

/// 幅 `word` の TBBUTTON の大きさ。
///
/// # 契約
/// - 後: 32 ビットは 20、x64 は 32 @test(sake::guests toolbar::the_default_host_matches_windows) @test(sake::guests x64toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn button_bytes(word: Word) -> u32 {
    match word {
        Word::Narrow => BUTTON_BYTES,
        Word::Wide => WIDE_BUTTON_BYTES,
    }
}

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
/// - 後: `list` + `index` × [`button_bytes`] @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn button_at(slot: Slot, word: Word) -> u32 {
    slot.index.wrapping_mul(button_bytes(word)).wrapping_add(slot.list)
}

/// TBBUTTON の語を [`Button`] の欄にしたもの (iString は文字の番地のまま)。
#[derive(Clone, Debug)]
pub struct Read {
    /// 文字の無いボタン。
    pub button: Button,
    /// iString。
    pub string: u64,
}

/// 32 ビットの TBBUTTON の 5 語を読む。
///
/// # 契約
/// - 後: 欄の順の値 @test(sake::guests toolbar::the_default_host_matches_windows)
#[must_use]
pub const fn read(words: &[u32; 5]) -> Read {
    let [bitmap, command, flags, data, string] = *words;
    let [state, style, ..] = flags.to_le_bytes();
    let [d0, d1, d2, d3] = data.to_le_bytes();
    let [s0, s1, s2, s3] = string.to_le_bytes();
    Read { button: Button { bitmap: bitmap.cast_signed(), command, state, style, data: u64::from_le_bytes([d0, d1, d2, d3, 0, 0, 0, 0]), label: None }, string: u64::from_le_bytes([s0, s1, s2, s3, 0, 0, 0, 0]) }
}

/// x64 の TBBUTTON の 8 語を読む (dwData と iString は 8 バイト)。
///
/// # 契約
/// - 後: 欄の順の値 @test(sake::guests x64toolbar::the_default_host_matches_windows)
#[must_use]
pub fn read_wide(words: &[u32; 8]) -> Read {
    let [bitmap, command, flags, _, data, data_high, string, string_high] = *words;
    let [state, style, ..] = flags.to_le_bytes();
    let joined = |low: u32, high: u32| u64::from(low) | u64::from(high) << 32;
    Read { button: Button { bitmap: bitmap.cast_signed(), command, state, style, data: joined(data, data_high), label: None }, string: joined(string, string_high) }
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

/// TB_GETBUTTON が書く幅 `word` の TBBUTTON の語 (文字の番地は 0)。
///
/// # 契約
/// - 拒む: 文字のあるボタンは `None` (実機の iString の値を測っていない)
/// - 後: 欄の順の語 @test(sake::guests toolbarex::the_default_host_matches_windows) @test(sake::guests x64toolbar::the_default_host_matches_windows)
#[must_use]
pub fn words(button: &Button, word: Word) -> Option<Vec<u32>> {
    let head = [button.bitmap.cast_unsigned(), button.command, u32::from_le_bytes([button.state, button.style, 0, 0])];
    let [d0, d1, d2, d3, d4, d5, d6, d7] = button.data.to_le_bytes();
    let (low, high) = (u32::from_le_bytes([d0, d1, d2, d3]), u32::from_le_bytes([d4, d5, d6, d7]));
    let tail: &[u32] = match word {
        Word::Narrow => &[low, 0],
        Word::Wide => &[0, low, high, 0, 0],
    };
    button.label.is_none().then(|| head.iter().chain(tail).copied().collect())
}
