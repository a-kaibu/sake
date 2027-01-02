//! 列を問う (LVM_GETCOLUMN) ときに書く欄と、列を消す (LVM_DELETECOLUMN) ときに替わる状態。
//!
//! Windows 実機 (guest/listcolumns.golden): 書くのは mask の欄だけ。書式は見出しの項目のもので HDF_STRING が付き、
//! 副項目は列を足したときの値のまま。列を消すと後の列が詰まり、番号 0 でない列なら項目のその番号の副項目の文字も詰まる。

#[cfg(test)]
mod tests;

use crate::cases::User32Case;
use crate::listview::order::Order;
use crate::listview::rows::{Column, Row};

/// LVCF_FMT。
const FMT: u32 = 0x01;
/// LVCF_WIDTH。
const WIDTH: u32 = 0x02;
/// LVCF_TEXT。
const TEXT: u32 = 0x04;
/// LVCF_SUBITEM。
const SUBITEM: u32 = 0x08;
/// LVCF_IMAGE。
const IMAGE: u32 = 0x10;
/// LVCF_ORDER。
const ORDER: u32 = 0x20;
/// HDF_STRING: 文字のある見出しの項目の書式の印。
const HDF_STRING: u32 = 0x4000;
/// LVCFMT_LEFT・LVCFMT_RIGHT・LVCFMT_CENTER の最後。
const LAST_ALIGNMENT: u32 = 2;

/// LVCOLUMN に書く欄。`None` の欄は書かない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report<'a> {
    /// fmt。
    pub format: Option<u32>,
    /// cx。
    pub width: Option<u32>,
    /// pszText の入れ物に書く文字。
    pub text: Option<&'a [u16]>,
    /// iSubItem。
    pub subitem: Option<u32>,
    /// iImage。
    pub image: Option<u32>,
    /// iOrder。
    pub order: Option<u32>,
}

/// 問われた列。
#[derive(Clone, Copy, Debug)]
pub struct Wanted<'a> {
    /// 列。
    pub columns: &'a [Column],
    /// 表示の順。
    pub order: &'a Order,
    /// 列の番号。
    pub index: u32,
    /// LVCOLUMN の mask。
    pub mask: u32,
}

/// 列を問う答え。無い列は `None` (FALSE)。
///
/// # 契約
/// - 拒む: 測っていない mask の旗と、左・右・中央でない書式の列の書式の問いは `ListItemForm`
/// - 後: mask の欄だけの [`Report`] @test(only_the_asked_fields_are_reported)
pub fn report(Wanted { columns, order, index, mask }: Wanted<'_>) -> Result<Option<Report<'_>>, User32Case> {
    let form = User32Case::ListItemForm;
    let Some(column) = usize::try_from(index).ok().and_then(|at| columns.get(at)) else {
        return Ok(None);
    };
    if mask & !(FMT | WIDTH | TEXT | SUBITEM | IMAGE | ORDER) != 0 || (mask & FMT != 0 && column.format > LAST_ALIGNMENT) {
        return Err(form);
    }
    let asked = |flag: u32| mask & flag != 0;
    let mut position = None;
    if asked(ORDER) {
        let at = order.columns().iter().position(|&one| one == index).ok_or(form)?;
        position = Some(u32::try_from(at).map_err(|std::num::TryFromIntError { .. }| form)?);
    }
    Ok(Some(Report {
        format: asked(FMT).then_some(column.format | HDF_STRING),
        width: asked(WIDTH).then_some(column.width),
        text: asked(TEXT).then_some(column.text.as_slice()),
        subitem: asked(SUBITEM).then_some(column.subitem),
        image: asked(IMAGE).then_some(0),
        order: position,
    }))
}

/// 列を消すと替わる状態。
#[derive(Debug)]
pub struct Removal<'a> {
    /// 列。
    pub columns: &'a mut Vec<Column>,
    /// 表示の順。
    pub order: &'a mut Order,
    /// 項目。
    pub rows: &'a mut [Row],
}

/// 番号 `index` の列を消して真。無い列は何も変えず偽。
///
/// # 契約
/// - 後: 列と表示の順から除き、番号 0 でなければ項目の副項目の文字を詰める @test(removing_a_column_closes_the_gap)
#[must_use]
pub fn remove(Removal { columns, order, rows }: Removal<'_>, index: u32) -> bool {
    let Ok(at) = usize::try_from(index) else { return false };
    if at >= columns.len() {
        return false;
    }
    columns.remove(at);
    order.remove(index);
    if at != 0 {
        for row in rows {
            row.remove_cell(index);
        }
    }
    true
}
