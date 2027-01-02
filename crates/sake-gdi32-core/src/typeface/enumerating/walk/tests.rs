//! 書体の一覧と、受け取ったフォントのファイルの面の食い違いが無いこと。

use sake_ordered::BTreeSet;

use sake_font::sysface::FontFile;
use sake_kernel32_core::codepage::wide;
use sake_winapi::guest::Guest;

use super::{Callee, FontWalk, Table, face};
use crate::dc::Hgdi;
use crate::testing::Placed;
use crate::typeface::enumerating::{CodePage, Enumerating, Listing};
use crate::typeface::listed::{FAMILY_ROWS_932, WIDE_LISTS, rows_of};
use crate::typeface::system::tests::msgothic;
use crate::typeface::system::{Asked, Choice, find};

/// 一覧の決まりだけの表: 測った一覧の全てを出すか。
struct Shows(bool);

impl Listing for Shows {
    fn is_dc(&self, _: Hgdi) -> bool {
        false
    }

    fn is_live(&self, _: Hgdi) -> bool {
        false
    }

    fn lists(&self, held: bool) -> bool {
        self.0 || held
    }
}

/// 測った表の全てと、その書体の数。
fn tables() -> Vec<(CodePage, Table, usize)> {
    let mut tables = vec![
        (CodePage::Western, Table::Fonts, rows_of(CodePage::Western).len()),
        (CodePage::Japanese, Table::Fonts, rows_of(CodePage::Japanese).len()),
        (CodePage::Japanese, Table::Families, FAMILY_ROWS_932.len()),
    ];
    tables.extend(WIDE_LISTS.iter().enumerate().filter(|(_, (page, ..))| *page == 932).map(|(list, (_, _, _, rows))| (CodePage::Japanese, Table::Wide(list), rows.len())));
    tables
}

/// 表の全ての書体を頼んだとき、列挙が渡す書体の番号。
fn shown(files: &[FontFile], all: bool, (page, table, count): (CodePage, Table, usize)) -> Vec<u16> {
    let shows = Shows(all);
    let mut memory = Placed::default();
    let state = Enumerating { table: &shows, files, guest: Guest::sole(&mut memory), code_page: page };
    let walk = FontWalk::begin(&state, Callee { target: 0, data: 0 }, table, 0..u16::try_from(count).unwrap());
    walk.waiting()
}

#[test]
fn the_supplied_list_shows_only_faces_with_files() {
    let gothic = |name: &[u16]| {
        let upright = name.strip_prefix(&[u16::from(b'@')]).unwrap_or(name);
        ["MS Gothic", "MS PGothic", "MS UI Gothic", "ＭＳ ゴシック", "ＭＳ Ｐゴシック"].iter().any(|known| known.encode_utf16().eq(upright.iter().copied()))
    };
    let files = msgothic();
    for (page, table, count) in tables() {
        let all: Vec<u16> = (0..u16::try_from(count).unwrap()).collect();
        let expected: Vec<u16> = all.iter().copied().filter(|&index| gothic(&face(page, table, index).unwrap())).collect();
        assert_eq!(shown(&files, false, (page, table, count)), expected, "{page:?} {table:?}");
        assert_eq!(shown(&[], false, (page, table, count)), [], "{page:?} {table:?}");
        assert_eq!(shown(&[], true, (page, table, count)), all, "{page:?} {table:?}");
    }
    let japanese = (CodePage::Japanese, Table::Fonts, rows_of(CodePage::Japanese).len());
    assert!(!shown(&files, false, japanese).is_empty());
}

#[test]
fn every_listed_face_is_found_by_its_name() {
    let files = msgothic();
    for (page, table) in [(CodePage::Western, Table::Fonts), (CodePage::Japanese, Table::Fonts), (CodePage::Japanese, Table::Families)] {
        let (names, count): (Vec<&[u8]>, usize) = match table {
            Table::Families => (FAMILY_ROWS_932.iter().map(|row| row.face).collect(), FAMILY_ROWS_932.len()),
            Table::Fonts | Table::Wide(_) | Table::WideFamilies => (rows_of(page).iter().map(|row| row.face).collect(), rows_of(page).len()),
        };
        let found: BTreeSet<u16> = shown(&files, false, (page, table, count)).into_iter().collect();
        for index in found {
            let name = names[usize::from(index)];
            let upright = name.strip_prefix(b"@").unwrap_or(name);
            let found = find(&files, upright, Asked { charset: 0x80, pitch_and_family: 0, weight: 0, italic: false }, page);
            assert_eq!(found.map(|face| face.choice), Some(Choice::Named), "{:?}", wide(name, page));
        }
    }
}
