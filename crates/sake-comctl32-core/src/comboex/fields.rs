//! COMBOBOXEXITEMW の欄の旗と、中のコンボボックスの知らせの語。

use super::{Change, Item};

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

/// CBEM_GETITEMW の COMBOBOXEXITEMW の番地と欄の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 番地。
    pub at: u32,
    /// 欄の旗。
    pub mask: u32,
}

/// 中のコンボボックスの WM_COMMAND の wParam と、外のウィンドウの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// wParam。
    pub wparam: u32,
    /// 外のウィンドウの番号。
    pub id: u32,
}

/// CBEM_GETITEMW が書く、数の欄の (番地、値) と、文字も書くか。
///
/// # 契約
/// - 拒む: 記録していない欄の旗は `None`
/// - 後: 旗のある欄だけ @test(the_fields_follow_the_mask) @test(sake::guests comboex::the_default_host_matches_windows)
#[must_use]
pub fn written(Asked { at, mask }: Asked, item: &Item) -> Option<(Vec<(u32, u32)>, bool)> {
    if mask & !MEASURED != 0 {
        return None;
    }
    let fields = [(IMAGE, 16, item.image.cast_unsigned()), (SELECTED, 20, item.selected_image.cast_unsigned()), (INDENT, 28, item.indent.cast_unsigned()), (LPARAM, 32, item.lparam)];
    let mut out = Vec::new();
    for (flag, offset, value) in fields {
        if mask & flag != 0 {
            out.push((at.wrapping_add(offset), value));
        }
    }
    Some((out, mask & TEXT != 0))
}

/// CBEM_SETITEMW の COMBOBOXEXITEMW の数の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbers {
    /// iImage。
    pub image: u32,
    /// iSelectedImage。
    pub selected: u32,
    /// iIndent。
    pub indent: u32,
    /// lParam。
    pub lparam: u32,
}

/// CBEM_SETITEMW の COMBOBOXEXITEMW の数の欄を、旗のある分だけ。文字は呼び出し側で読む。
///
/// # 契約
/// - 拒む: 記録していない欄の旗は `None`
/// - 後: 旗のある欄だけ `Some` @test(the_changed_fields_follow_the_mask)
#[must_use]
pub fn changed(mask: u32, Numbers { image, selected, indent, lparam }: Numbers) -> Option<Change> {
    if mask & !MEASURED != 0 {
        return None;
    }
    let given = |flag: u32, value: u32| (mask & flag != 0).then_some(value);
    Some(Change { text: None, image: given(IMAGE, image).map(u32::cast_signed), selected_image: given(SELECTED, selected).map(u32::cast_signed), indent: given(INDENT, indent).map(u32::cast_signed), lparam: given(LPARAM, lparam) })
}

/// CBEM_GETITEMW の旗 `mask` のうち、親に CBEN_GETDISPINFOW で尋ねる旗。画像の値が無いものだけ。
///
/// # 契約
/// - 後: 旗のうち値の無い画像のもの @test(only_missing_images_are_asked_for)
#[must_use]
pub const fn asked_of_parent(mask: u32, images: [i32; 2]) -> u32 {
    let [image, selected] = images;
    let mut asked = 0;
    if image == super::IMAGE_CALLBACK {
        asked |= IMAGE;
    }
    if selected == super::IMAGE_CALLBACK {
        asked |= SELECTED;
    }
    asked & mask
}

/// 中のコンボボックスの知らせが CBN_EDITCHANGE なら、外のウィンドウが親へ送る wParam。
///
/// # 契約
/// - 拒む: 他の知らせは `None`
/// - 後: 上位は知らせ、下位は `id` @test(the_fields_follow_the_mask)
#[must_use]
pub const fn edit_change(Command { wparam, id }: Command) -> Option<u32> {
    if wparam >> 16 == CBN_EDITCHANGE { Some(CBN_EDITCHANGE << 16 | (id & 0xFFFF)) } else { None }
}
