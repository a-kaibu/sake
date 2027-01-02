//! 一覧の状態だけから答える問い (Windows 実機 guest/listview.golden・guest/listmark.golden)。知らせは送らない。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent};

use crate::cases::User32Case;
use crate::listview::{self as model, Mask};
use crate::listview::rows::{Column, Row};

const LVM_GETITEMCOUNT: u32 = 0x1004;
const LVM_GETNEXTITEM: u32 = 0x100C;
const LVM_GETCOLUMNWIDTH: u32 = 0x101D;
const LVM_GETITEMSTATE: u32 = 0x102C;
const LVM_GETSELECTEDCOUNT: u32 = 0x1032;
const LVM_GETSELECTIONMARK: u32 = 0x1042;
const LVM_SETSELECTIONMARK: u32 = 0x1043;
const CCM_SETUNICODEFORMAT: u32 = 0x2005;
const CCM_GETUNICODEFORMAT: u32 = 0x2006;

/// 全ての項目と、無い項目 (-1)。
const NONE: u32 = u32::MAX;

/// 問いの見る一覧の欄。
#[derive(Debug)]
pub struct Table<'a> {
    /// 列。
    pub columns: &'a [Column],
    /// 項目。
    pub rows: &'a [Row],
    /// 選びの起点。
    pub mark: &'a mut Option<u32>,
    /// 親に W の知らせを送るか。
    pub encoding: &'a mut Encoding,
}

/// メッセージと引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Query {
    /// 番号。
    pub message: u32,
    /// wParam。
    pub wparam: u32,
    /// lParam。
    pub lparam: u32,
}

/// 一覧の状態だけで答える問いなら、その答え。他のメッセージは `None`。
///
/// # 契約
/// - 拒む: 測った形の他の LVM_GETNEXTITEM の旗と、列の無い LVM_GETCOLUMNWIDTH は `ListItemForm`。項目の数が 32 ビットを超えれば `ListItemForm`
/// - 後: 上の問いの答え。範囲の外の番号の LVM_SETSELECTIONMARK は起点を替えず、-1 は起点を外す。答えは前の起点 @test(a_mark_is_answered_and_replaced) @test(counts_match_the_rows) @test(a_width_past_the_end_is_the_last)
#[must_use]
pub fn answer(table: Table<'_>, Query { message, wparam, lparam }: Query) -> Option<Result<u32, User32Case>> {
    let Table { columns, rows, mark, encoding } = table;
    let states = || rows.iter().map(|row| row.state).collect::<Vec<u32>>();
    let row = |at: u32| rows.get(usize::try_from(at).ok()?);
    let form = User32Case::ListItemForm;
    Some(match message {
        LVM_GETITEMCOUNT => u32::try_from(rows.len()).map_err(|_| form),
        LVM_GETSELECTEDCOUNT => model::count(&states(), model::SELECTED).ok_or(form),
        LVM_GETNEXTITEM if model::held(lparam) => Ok(model::next(&states(), (wparam != NONE).then_some(wparam), lparam).absent(Absent::NotFound, NONE)),
        LVM_GETNEXTITEM => Err(form),
        LVM_GETITEMSTATE => Ok(row(wparam).map(|row| Mask(lparam).of(row.state)).absent(Absent::NotFound, 0)),
        LVM_GETCOLUMNWIDTH => usize::try_from(wparam).ok().and_then(|at| columns.get(at)).or_else(|| columns.last()).map(|column| column.width).ok_or(form),
        LVM_GETSELECTIONMARK => Ok(mark.absent(Absent::NotFound, NONE)),
        LVM_SETSELECTIONMARK => {
            let old = mark.absent(Absent::NotFound, NONE);
            if lparam == NONE {
                *mark = None;
            } else if row(lparam).is_some() {
                *mark = Some(lparam);
            }
            Ok(old)
        }
        CCM_GETUNICODEFORMAT => Ok(encoding.pick(0, 1)),
        CCM_SETUNICODEFORMAT => Ok(core::mem::replace(encoding, if wparam == 0 { Encoding::Ansi } else { Encoding::Wide }).pick(0, 1)),
        _ => return None,
    })
}
