//! COMBOBOXEXITEMW の欄の旗と、中のコンボボックスの知らせの語。

use super::Item;

/// CBEIF_TEXT・CBEIF_IMAGE・CBEIF_SELECTEDIMAGE・CBEIF_INDENT・CBEIF_LPARAM。
const TEXT: u32 = 0x01;
const IMAGE: u32 = 0x02;
const SELECTED: u32 = 0x04;
const INDENT: u32 = 0x10;
const LPARAM: u32 = 0x20;
/// 記録した項目の欄の組。
const MEASURED: u32 = TEXT | IMAGE | SELECTED | INDENT | LPARAM;
/// CBN_EDITCHANGE。
const CBN_EDITCHANGE: u32 = 5;

/// 欄の旗 `mask` の項目を足せるか。
///
/// # 契約
/// - 後: 文字・画像・選んだ画像・字下げが揃っていて、他は lParam だけなら真 @test(the_fields_follow_the_mask)
#[must_use]
pub const fn insertable(mask: u32) -> bool {
    mask | LPARAM == MEASURED
}

/// CBEM_GETITEMW が旗 `mask` で書く、数の欄の (COMBOBOXEXITEMW の中の位置、値) と、文字も書くか。
///
/// # 契約
/// - 拒む: 記録していない欄の旗は `None`
/// - 後: 旗のある欄だけ @test(the_fields_follow_the_mask) @test(sake::guests comboex::the_default_host_matches_windows)
#[must_use]
pub fn written(mask: u32, item: &Item) -> Option<(Vec<(u32, u32)>, bool)> {
    if mask & !MEASURED != 0 {
        return None;
    }
    let fields = [(IMAGE, 16, item.image.cast_unsigned()), (SELECTED, 20, item.selected_image.cast_unsigned()), (INDENT, 28, item.indent.cast_unsigned()), (LPARAM, 32, item.lparam)];
    let mut out = Vec::new();
    for (flag, offset, value) in fields {
        if mask & flag != 0 {
            out.push((offset, value));
        }
    }
    Some((out, mask & TEXT != 0))
}

/// 中のコンボボックスの WM_COMMAND の wParam が CBN_EDITCHANGE なら、番号 `id` の外のウィンドウが親へ送る wParam。
///
/// # 契約
/// - 拒む: 他の知らせは `None`
/// - 後: 上位は知らせ、下位は `id` @test(the_fields_follow_the_mask)
#[must_use]
pub const fn edit_change(wparam: u32, id: u32) -> Option<u32> {
    if wparam >> 16 == CBN_EDITCHANGE { Some(CBN_EDITCHANGE << 16 | (id & 0xFFFF)) } else { None }
}
