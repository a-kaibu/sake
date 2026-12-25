//! 書体の一覧と、受け取ったフォントのファイルの面の食い違いが無いこと。

use super::{Table, FontWalk, face, rows_of};
use crate::run::{CodePage, FontList};
use crate::win::gdi32::Gdi;
use crate::win::gdi32::text::fontlist::{FAMILY_ROWS_932, WIDE_LISTS_932};
use crate::win::gdi32::text::system::tests::msgothic;
use crate::win::gdi32::text::system::{Asked, Choice, find};
use crate::win::kernel32::codepage::wide;

/// 測った表の全てと、その書体の数。
fn tables() -> Vec<(CodePage, Table, usize)> {
    let mut tables = vec![
        (CodePage::Western, Table::Fonts, rows_of(CodePage::Western).len()),
        (CodePage::Japanese, Table::Fonts, rows_of(CodePage::Japanese).len()),
        (CodePage::Japanese, Table::Families, FAMILY_ROWS_932.len()),
    ];
    tables.extend(WIDE_LISTS_932.iter().enumerate().map(|(list, (_, _, rows))| (CodePage::Japanese, Table::Wide(list), rows.len())));
    tables
}

/// 表の全ての書体を頼んだとき、列挙が渡す書体の番号。
fn shown(gdi: &Gdi, page: CodePage, table: Table, count: usize) -> Vec<u16> {
    let mut walk = FontWalk::begin(gdi, page, (0, 0), table, 0..u16::try_from(count).unwrap());
    std::iter::from_fn(|| walk.pop()).map(|(_, index)| index).collect()
}

#[test]
fn the_supplied_list_shows_only_faces_with_files() {
    let gothic = |name: &[u16]| {
        let upright = name.strip_prefix(&[u16::from(b'@')]).unwrap_or(name);
        ["MS Gothic", "MS PGothic", "MS UI Gothic", "ＭＳ ゴシック", "ＭＳ Ｐゴシック"].iter().any(|known| known.encode_utf16().eq(upright.iter().copied()))
    };
    for (page, table, count) in tables() {
        let all: Vec<u16> = (0..u16::try_from(count).unwrap()).collect();
        let expected: Vec<u16> = all.iter().copied().filter(|&index| gothic(&face(page, table, index).unwrap())).collect();
        let files = Gdi { system: msgothic(), ..Gdi::default() };
        assert_eq!(shown(&files, page, table, count), expected, "{page:?} {table:?}");
        assert_eq!(shown(&Gdi::default(), page, table, count), [], "{page:?} {table:?}");
        let measured = Gdi { font_list: FontList::Measured, ..Gdi::default() };
        assert_eq!(shown(&measured, page, table, count), all, "{page:?} {table:?}");
    }
    let japanese = Gdi { system: msgothic(), ..Gdi::default() };
    assert!(!shown(&japanese, CodePage::Japanese, Table::Fonts, rows_of(CodePage::Japanese).len()).is_empty());
}

#[test]
fn every_listed_face_is_found_by_its_name() {
    let gdi = Gdi { system: msgothic(), ..Gdi::default() };
    for (page, table) in [(CodePage::Western, Table::Fonts), (CodePage::Japanese, Table::Fonts), (CodePage::Japanese, Table::Families)] {
        let (names, count): (Vec<&[u8]>, usize) = match table {
            Table::Families => (FAMILY_ROWS_932.iter().map(|row| row.face).collect(), FAMILY_ROWS_932.len()),
            Table::Fonts | Table::Wide(_) | Table::WideFamilies => (rows_of(page).iter().map(|row| row.face).collect(), rows_of(page).len()),
        };
        for index in shown(&gdi, page, table, count) {
            let name = names[usize::from(index)];
            let upright = name.strip_prefix(b"@").unwrap_or(name);
            let found = find(&gdi.system, upright, Asked { charset: 0x80, pitch_and_family: 0 }, page);
            assert_eq!(found.map(|face| face.choice), Some(Choice::Named), "{:?}", wide(name, page));
        }
    }
}
