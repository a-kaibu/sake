//! 途中の書体の列挙。
//!
//! 列挙は [`FontWalk::begin`] だけが始める。測った一覧の書体は、機械に有るフォント ([`crate::run::FontList`]) に絞ってから渡すので、
//! 絞らない一覧を呼び戻しへ渡す道は無い。

use super::{FAMILY_ROWS_932, Table, WIDE_FAMILY_ROWS, rows_of, wide};
use crate::run::CodePage;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::text::system::held;
use crate::win::kernel32::codepage;
use crate::win::kernel32::ctype::upper;

/// 途中の列挙: 呼び戻し、lParam、表、まだ渡していない書体の表の番号 (次に渡すものが最後)。
#[derive(Debug)]
pub struct FontWalk {
    proc_addr: u32,
    data: u32,
    table: Table,
    rest: Vec<u16>,
}

/// 表の書体の名前の UTF-16。
///
/// # 契約
/// - 拒む: 表に無い番号か、コードページで読めない名前なら `None`
/// - 後: その書体の LOGFONT の名前 @test(the_supplied_list_shows_only_faces_with_files)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(CodePage, Table, u16) -> Option<Vec<u16>>)]
fn face(page: CodePage, table: Table, index: u16) -> Option<Vec<u16>> {
    match table {
        Table::Fonts => codepage::wide(rows_of(page).get(usize::from(index))?.face, page),
        Table::Families => codepage::wide(FAMILY_ROWS_932.get(usize::from(index))?.face, page),
        Table::Wide(list) => Some(wide::listed(list, index)?.face.to_vec()),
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
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Gdi, CodePage, Table, u16) -> bool)]
fn has_file(gdi: &Gdi, page: CodePage, table: Table, index: u16) -> bool {
    face(page, table, index).is_some_and(|name| {
        let want: Vec<u16> = name.strip_prefix(&[u16::from(b'@')]).unwrap_or(&name).iter().copied().map(upper).collect();
        held(&gdi.system, &want, page).is_some()
    })
}

impl FontWalk {
    /// 表 `table` の番号 `rows` の書体を、呼び戻し `proc_addr` へ lParam `data` を添えて渡す列挙。
    ///
    /// # 契約
    /// - 後: `rows` のうち機械の一覧に出す書体 ([`crate::run::FontList::shows`]) を、同じ順に渡す列挙 @test(the_supplied_list_shows_only_faces_with_files) @test(sake::guests fontenum::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Gdi, CodePage, (u32, u32), Table, _) -> FontWalk)]
    pub(super) fn begin(gdi: &Gdi, page: CodePage, (proc_addr, data): (u32, u32), table: Table, rows: impl DoubleEndedIterator<Item = u16>) -> FontWalk {
        let rest = rows.rev().filter(|&index| gdi.font_list.shows(has_file(gdi, page, table, index))).collect();
        FontWalk { proc_addr, data, table, rest }
    }

    /// 次に渡す書体の表と番号。
    ///
    /// # 契約
    /// - 拒む: 残りが無ければ `None`
    /// - 後: 残りから外した、次の書体の表と番号 @test(sake::guests fontenum::the_default_host_matches_windows)
    /// - 変える: self.rest
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self) -> Option<(Table, u16)>)]
    pub(super) fn pop(&mut self) -> Option<(Table, u16)> {
        self.rest.pop().map(|index| (self.table, index))
    }

    /// 呼び戻しの番地と lParam。
    ///
    /// # 契約
    /// - 後: 始めたときの呼び戻しの番地と lParam @test(sake::guests fontenum::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地と値はどの値でも (返すだけ)
    #[flux_rs::spec(fn(&Self) -> (u32, u32))]
    pub(super) const fn call(&self) -> (u32, u32) {
        (self.proc_addr, self.data)
    }
}

#[cfg(test)]
mod tests;
