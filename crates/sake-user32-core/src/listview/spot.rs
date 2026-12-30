//! LVM_GETITEMRECT の矩形と LVM_HITTEST の旗 (Windows 実機 guest/listview.golden・guest/listimages.golden・guest/listfont.golden)。

#[cfg(test)]
mod tests;

use crate::cases::User32Case;
use crate::listview::label::{self, Part};
use crate::listview::scroll::Width;

/// 行の全体。
const LVIR_BOUNDS: u32 = 0;
const LVIR_ICON: u32 = 1;
const LVIR_LABEL: u32 = 2;
const LVIR_SELECTBOUNDS: u32 = 3;

const LVHT_NOWHERE: u32 = 0x0001;
const LVHT_ONITEMICON: u32 = 0x0002;
const LVHT_ONITEMLABEL: u32 = 0x0004;
/// 行全体を選ぶ一覧の、像と文字の外の列の中。
const LVHT_ONITEM: u32 = 0x000E;

/// 項目の行の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// 行の全体 (左、上、右、下)。
    pub bounds: [u32; 4],
    /// 最初の列の幅。
    pub column: u32,
    /// 文字の左端 (像の右端)。
    pub after: u32,
    /// 行全体を選ぶ一覧か。
    pub full: bool,
}

/// LVM_GETITEMRECT の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemRect {
    /// この四つの語。
    Words([u32; 4]),
    /// 左端は 2、右端は文字の終わり ([`label::Label::right`])、上と下は行の通り。
    UpToText,
}

/// 矩形の種類 `code` (LVIR_*) の矩形。
///
/// # 契約
/// - 拒む: 四つの他の `code` は `ListItemForm`
/// - 後: 全体、像、文字の列、選びの矩形。行全体を選ばない一覧の選びは文字の終わりまで @test(the_rects_split_the_first_column)
pub const fn item_rect(Line { bounds: [left, top, right, bottom], column, after, full }: Line, code: u32) -> Result<ItemRect, User32Case> {
    Ok(ItemRect::Words(match code {
        LVIR_BOUNDS => [left, top, right, bottom],
        LVIR_ICON => [label::LEFT, top, after, bottom],
        LVIR_LABEL => [after, top, column, bottom],
        LVIR_SELECTBOUNDS if full => [left, top, right, bottom],
        LVIR_SELECTBOUNDS => return Ok(ItemRect::UpToText),
        _ => return Err(User32Case::ListItemForm),
    }))
}

/// 点の当たる場所: 旗と、項目の上か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touch {
    /// LVHT_* の旗。
    pub flags: u32,
    /// 項目の上か。
    pub on_item: bool,
}

/// 項目の行の上でない点。
pub const NOWHERE: Touch = Touch { flags: LVHT_NOWHERE, on_item: false };

/// 項目の行の上の横の位置 `x` の点。`part` は像か文字に当たるか。
///
/// # 契約
/// - 後: 像と文字はその旗。他は、行全体を選ぶ一覧の列の中なら項目の上、そうでなければ [`NOWHERE`] @test(a_full_row_takes_the_other_columns)
#[must_use]
pub fn touch(part: Option<Part>, full: bool, x: i32, widths: &[Width]) -> Touch {
    let flags = match part {
        Some(Part::Icon) => LVHT_ONITEMICON,
        Some(Part::Label) => LVHT_ONITEMLABEL,
        None => {
            if !full || x < 0 || label::missed(x, widths) == Some(-1) {
                return NOWHERE;
            }
            LVHT_ONITEM
        }
    };
    Touch { flags, on_item: true }
}

/// 当たり判定の一覧。
#[derive(Clone, Copy, Debug)]
pub struct Probed {
    /// 行全体を選ぶか。
    pub full: bool,
    /// 小さい像があるか。
    pub icon: bool,
    /// 見出しの高さ。
    pub header: u32,
}

/// LVM_HITTEST の点を受けられるか。
///
/// # 契約
/// - 拒む: 像の無い行全体の選びと、見出しの上の点は測っていないので `ListItemForm` @test(only_measured_points_are_probed)
pub fn probeable(Probed { full, icon, header }: Probed, y: i32) -> Result<(), User32Case> {
    if full && !icon {
        return Err(User32Case::ListItemForm);
    }
    if u32::try_from(y).is_ok_and(|y| y < header) {
        return Err(User32Case::ListItemForm);
    }
    Ok(())
}

/// 押した所を項目に当てられるか。
///
/// # 契約
/// - 拒む: 像か行全体の選びのある一覧は `UnmeasuredControlStyle` @test(only_measured_points_are_probed)
pub const fn clickable(Probed { full, icon, .. }: Probed) -> Result<(), User32Case> {
    if icon || full {
        return Err(User32Case::UnmeasuredControlStyle);
    }
    Ok(())
}

/// WM_SETFONT を受けられるか。
///
/// # 契約
/// - 拒む: 見出しか像のある一覧の行は測っていないので `UnmeasuredControlStyle` @test(only_measured_points_are_probed)
pub const fn fontable(Probed { icon, header, .. }: Probed) -> Result<(), User32Case> {
    if header != 0 || icon {
        return Err(User32Case::UnmeasuredControlStyle);
    }
    Ok(())
}
