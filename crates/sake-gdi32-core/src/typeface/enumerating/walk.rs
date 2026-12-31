//! 途中の書体の列挙。
//!
//! 列挙は [`FontWalk::begin`] だけが始める。測った一覧の書体は、機械に有るフォントに絞ってから渡すので、絞らない一覧を
//! 呼び戻しへ渡す道は無い。

use sake_num::{Absent, OrAbsent};
use sake_kernel32_core::codepage::wide;
use sake_kernel32_core::ctype::upper;
use sake_core::end::Broken;

use super::{CodePage, Enumerating, Halt, NOTHING, Save, Step, Visit, advance};
use crate::typeface::listed::{FAMILY_ROWS_932, WIDE_FAMILY_ROWS, listed_wide, rows_of};
use crate::typeface::system::held;

/// 列挙の表の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Table {
    /// EnumFontFamiliesExA の `FONT_ROWS`。
    Fonts,
    /// EnumFontFamiliesA の `FAMILY_ROWS_932`。
    Families,
    /// EnumFontFamiliesExW の `WIDE_LISTS` の、この番号の列挙。
    Wide(usize),
    /// EnumFontFamiliesW と EnumFontsW の `WIDE_FAMILY_ROWS`。
    WideFamilies,
}

/// 呼び戻しの番地と lParam。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Callee {
    /// 呼び戻し。
    pub(super) target: u32,
    /// lParam。
    pub(super) data: u64,
}

/// 途中の列挙: 呼び戻し、表、まだ渡していない書体の表の番号 (次に渡すものが最後)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct FontWalk {
    callee: Callee,
    table: Table,
    rest: Vec<u16>,
}

/// 表の書体の名前の UTF-16。
///
/// # 契約
/// - 拒む: 表に無い番号か、コードページで読めない名前なら `None`
/// - 後: その書体の LOGFONT の名前 @test(the_supplied_list_shows_only_faces_with_files)
pub(super) fn face(page: CodePage, table: Table, index: u16) -> Option<Vec<u16>> {
    match table {
        Table::Fonts => wide(rows_of(page).get(usize::from(index))?.face, page),
        Table::Families => wide(FAMILY_ROWS_932.get(usize::from(index))?.face, page),
        Table::Wide(list) => Some(listed_wide(list, index)?.face.to_vec()),
        Table::WideFamilies => {
            let [name, _, _] = WIDE_FAMILY_ROWS.get(usize::from(index))?.names;
            Some(name.encode_utf16().collect())
        }
    }
}

/// 表の書体の面が、受け取ったフォントのファイルに有るか (縦書きの書体は `@` を除いた名前の面)。
///
/// # 契約
/// - 後: 名前を [`held`] で選べれば真 @test(the_supplied_list_shows_only_faces_with_files) @test(every_listed_face_is_found_by_its_name)
fn has_file(state: &Enumerating<'_>, table: Table, index: u16) -> bool {
    face(state.code_page, table, index).is_some_and(|name| {
        let want: Vec<u16> = name.strip_prefix(&[u16::from(b'@')]).absent(Absent::Omitted, &name).iter().copied().map(upper).collect();
        held(state.files, &want, state.code_page).is_some()
    })
}

impl FontWalk {
    /// 表 `table` の番号 `rows` のうち、機械の一覧に出す書体を、同じ順に渡す列挙。
    ///
    /// # 契約
    /// - 後: 上の通り @test(the_supplied_list_shows_only_faces_with_files) @test(sake::guests fontenum::the_default_host_matches_windows)
    pub(super) fn begin(state: &Enumerating<'_>, callee: Callee, table: Table, rows: impl DoubleEndedIterator<Item = u16>) -> FontWalk {
        let rest = rows.rev().filter(|&index| state.table.lists(has_file(state, table, index))).collect();
        FontWalk { callee, table, rest }
    }

    /// 始めの一手: 最初の書体の呼び戻し。書体が無ければ呼ばずに 1。
    ///
    /// # 契約
    /// - 拒む: [`FontWalk::visit`] の拒むもの
    /// - 後: 上の通り @test(sake::guests fontenum::the_default_host_matches_windows)
    pub(super) fn start(self, code_page: CodePage) -> Result<Step<Visit, FontWalk>, Halt> {
        advance(code_page, self, NOTHING)
    }

    /// 次に渡す書体の呼び戻し。残りが無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 表に無い番号なら `Halt::Broken`
    /// - 後: 残りから外した次の書体の呼び戻し @test(sake::guests fontenum::the_default_host_matches_windows)
    pub(super) fn visit(&mut self, page: CodePage) -> Result<Option<Visit>, Halt> {
        let Some(index) = self.rest.pop() else {
            return Ok(None);
        };
        let missing = || Halt::Broken(Broken::State("書体の表に無い番号"));
        let (font, metrics, kind) = match self.table {
            Table::Fonts => {
                let listed = rows_of(page).get(usize::from(index)).ok_or_else(missing)?;
                (listed.enum_log_font(), listed.metrics(), listed.kind)
            }
            Table::Wide(list) => {
                let listed = listed_wide(list, index).ok_or_else(missing)?;
                (listed.enum_log_font(), listed.metrics(), listed.kind)
            }
            Table::WideFamilies => {
                let listed = WIDE_FAMILY_ROWS.get(usize::from(index)).ok_or_else(missing)?;
                (listed.enum_log_font(), listed.metrics(), listed.kind)
            }
            Table::Families => {
                let listed = FAMILY_ROWS_932.get(usize::from(index)).ok_or_else(missing)?;
                (listed.enum_log_font(), listed.metrics(), listed.kind)
            }
        };
        Ok(Some(Visit { target: self.callee.target, font, metrics, kind, data: self.callee.data }))
    }

    /// まだ渡していない書体の番号 (渡す順)。
    #[cfg(test)]
    pub(super) fn waiting(&self) -> Vec<u16> {
        self.rest.iter().rev().copied().collect()
    }
}

#[cfg(test)]
mod tests;
