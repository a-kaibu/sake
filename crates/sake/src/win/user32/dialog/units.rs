//! ダイアログの単位と書体の高さと文字列の換え方。

use crate::run::CodePage;
use crate::win::kernel32::muldiv::mul_div;

/// 画面の縦の論理の点の数 (LOGPIXELSY)。
const LOGPIXELSY: i32 = 96;

/// ダイアログの単位 (x, y, cx, cy) を基準の単位 `units` で画素にする (各々を MulDiv。横は 4、縦は 8 で割る)。
///
/// # 契約
/// - 後: x と cx は MulDiv(値, 横, 4)、y と cy は MulDiv(値, 縦, 8) (Windows 実機 guest/dialog.golden の map と子の rect) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_dialog_units_to_pixels)
///
/// 篩型で絞らない: 値はどの値でも (MulDiv で計算する)
#[flux_rs::spec(fn([i32; 4], (i32, i32)) -> [i32; 4])]
#[must_use]
pub fn to_pixels([x, y, cx, cy]: [i32; 4], (across, down): (i32, i32)) -> [i32; 4] {
    [mul_div(x, across, 4), mul_div(y, down, 8), mul_div(cx, across, 4), mul_div(cy, down, 8)]
}

/// 大きさ `size` の箱を範囲 `low`..`high` の真ん中に置いた左端 (Windows 実機 guest/dialog.golden の center_dx: 割り算は切り捨て)。
///
/// # 契約
/// - 拒む: 左端が 32 ビットに収まらなければ `None`
/// - 後: `low` + (`high` - `low` - `size`) / 2 (0 へ向けて切り捨て) @kani(user_dialog_centered)
///
/// 篩型で絞らない: 値はどの値でも (64 ビットで計算して収まらなければ拒む)
#[flux_rs::spec(fn(i32, i32, i32) -> Option<i32>)]
#[must_use]
pub fn centered(low: i32, high: i32, size: i32) -> Option<i32> {
    let room = i64::from(high).checked_sub(i64::from(low))?.checked_sub(i64::from(size))?;
    i32::try_from(i64::from(low).checked_add(room.checked_div(2)?)?).ok()
}

/// テンプレートの書体のポイントの LOGFONT の高さ (-MulDiv(ポイント, LOGPIXELSY, 72))。
///
/// # 契約
/// - 後: 8 ポイントは -11 (Windows 実機 guest/dialog.golden の font.height) @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: ポイントはどの値でも (MulDiv で計算する)
#[must_use]
#[flux_rs::spec(fn(u16) -> i32)]
pub(super) fn font_height(points: u16) -> i32 {
    mul_div(i32::from(points), LOGPIXELSY, 72).saturating_neg()
}

/// UTF-16 の文字列を設定の code page (ANSI) のバイトにする。
///
/// # 契約
/// - 拒む: 1252 の、ASCII でも仮名でも漢字 (U+4E00 から U+9FFF) でもない文字、932 の文字の無い字なら `None`
/// - 後: ASCII はそのまま、932 は WideCharToMultiByte(932) の厳密な変換のバイト、1252 の仮名と漢字は `?` (Windows guest/dxmenuja.golden の text) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dxmenuja::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(CodePage, &[u16]) -> Option<Vec<u8>>)]
pub(in crate::win::user32) fn ansi(code_page: CodePage, units: &[u16]) -> Option<Vec<u8>> {
    let ascii = |unit: u16| u8::try_from(unit).ok().filter(u8::is_ascii);
    if let Some(bytes) = units.iter().map(|unit| ascii(*unit)).collect::<Option<Vec<u8>>>() {
        return Some(bytes);
    }
    match code_page {
        CodePage::Western => units.iter().map(|unit| ascii(*unit).or(matches!(unit, 0x3040..=0x30FF | 0x4E00..=0x9FFF).then_some(b'?'))).collect(),
        CodePage::Japanese => {
            let filled = crate::win::kernel32::codepage::encode_into(units, false, b'?', None);
            (!filled.used).then_some(filled.bytes)
        }
    }
}
