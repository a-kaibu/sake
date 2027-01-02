//! 親の答えの後の項目の書き換え、消すこと、知らせの形式 (Windows 実機 guest/listview.golden・guest/listwide.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use super::{Differs, edited, mark_deleted, Removed};
use super::rows::Row;
use crate::cases::User32Case;

/// LVIF_IMAGE。
const LVIF_IMAGE: u32 = 0x0002;
/// LVIF_PARAM。
const LVIF_PARAM: u32 = 0x0004;
/// WM_NOTIFYFORMAT の答えの ANSI と UNICODE。
const NFR_ANSI: u32 = 1;
const NFR_UNICODE: u32 = 2;

/// 文字の書き換え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    /// 替えない。
    Keep,
    /// 置き換える (`None` は親に問う文字)。
    Set(Option<Vec<u16>>),
}

/// LVM_SETITEMA・LVM_SETITEMTEXTA の通った書き換え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// 項目。
    pub item: u32,
    /// LVIF_*。
    pub mask: u32,
    /// 副項目。
    pub subitem: u32,
    /// 文字の書き換え。
    pub cell: Cell,
    /// 利用者の値。
    pub param: u32,
    /// 像の番号。
    pub image: u32,
}

/// 書き換えを当てる。知らせる欄 (LVIF_*) を返し、知らせが要らなければ `None`。
///
/// # 契約
/// - 後: 文字と、`mask` にあれば像の番号と利用者の値を替える。項目が無いか副項目か、替えた欄の無い書き換えは `None` @test(an_edit_tells_only_about_the_first_column)
pub fn apply(rows: &mut [Row], edit: Edit) -> Option<u32> {
    let Edit { item, mask, subitem, cell, param, image } = edit;
    let row = rows.get_mut(usize::try_from(item).ok()?)?;
    let changed = edited(mask, Differs { image: row.image != image, param: row.param != param });
    if let Cell::Set(text) = cell {
        row.set_cell(subitem, text);
    }
    if mask & LVIF_PARAM != 0 {
        row.param = param;
    }
    if mask & LVIF_IMAGE != 0 {
        row.image = image;
    }
    (subitem == 0 && changed != 0).then_some(changed)
}

/// 項目 `item` を消して、起点を直す。無い項目は何もしない。
///
/// # 契約
/// - 後: 上の通り。起点は [`mark_deleted`] の通り @test(removing_a_row_moves_the_mark)
pub fn remove(rows: &mut Vec<Row>, mark: &mut Option<u32>, item: u32) {
    let Some(at) = usize::try_from(item).ok().filter(|&at| at < rows.len()) else { return };
    rows.remove(at);
    let Ok(left) = u32::try_from(rows.len()) else { return };
    *mark = mark_deleted(*mark, Removed { at: item, left });
}

/// 親の WM_NOTIFYFORMAT の答え `answer` が選ぶ、知らせの文字種。
///
/// # 契約
/// - 拒む: ANSI でも UNICODE でもない答えは `NonDefaultAnswer`
/// - 後: NFR_UNICODE は W 版、NFR_ANSI は A 版 @test(only_the_two_formats_are_taken)
pub const fn notice_encoding(answer: u32) -> Result<Encoding, User32Case> {
    match answer {
        NFR_ANSI => Ok(Encoding::Ansi),
        NFR_UNICODE => Ok(Encoding::Wide),
        _ => Err(User32Case::NonDefaultAnswer),
    }
}
