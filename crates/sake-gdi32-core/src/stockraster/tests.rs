//! 点の文字のフォントのファイルの読み方を、`sake-ci fonts` の置く .fon で確かめる。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;

use super::{Cell, Raster, Rasters, StockRaster, linked};
use crate::typeface::system::tests::msgothic;

/// `code_page` の標準のフォント `stock` を、試験の機械のフォントから読む。
fn read(code_page: CodePage, stock: StockRaster) -> Raster {
    Raster::parse(&sake_testkit::machine_font(stock.file(code_page)).unwrap()).unwrap()
}

#[test]
fn the_stock_raster_files_are_read() {
    let face = |code_page, stock| (String::from_utf8(read(code_page, stock).face).unwrap(), read(code_page, stock).longs[0]);
    assert_eq!(StockRaster::ALL.map(|stock| face(CodePage::Western, stock)), [("Terminal".to_owned(), 12), ("System".to_owned(), 16), ("Fixedsys".to_owned(), 15)]);
    assert_eq!(StockRaster::ALL.map(|stock| face(CodePage::Japanese, stock)), [("Terminal".to_owned(), 18), ("System".to_owned(), 18), ("FixedSys".to_owned(), 18)]);
    // 西欧の OEM_FIXED_FONT の「|」は、8 × 12 の升の中の縦の線。
    let oem = read(CodePage::Western, StockRaster::Oem);
    let mut drawn = oem.cells(b"|").unwrap();
    let Some((Cell::Own(bar), 1)) = drawn.pop() else { panic!("1 バイトの字でない") };
    assert!(drawn.is_empty());
    let columns: sake_ordered::BTreeSet<i64> = bar.lit.iter().map(|(column, _)| *column).collect();
    assert_eq!(columns.len(), 2, "{:?}", bar.lit);
    assert!(bar.lit.iter().all(|(column, row)| (0..8).contains(column) && (0..12).contains(row)));
    // 日本語のフォントは先のバイトと続くバイトを一つの字にし、幅は半分の字二つ。
    let japanese = read(CodePage::Japanese, StockRaster::Oem);
    let cells = japanese.cells(b"a\x82\xa0\xb1").unwrap();
    assert_eq!(cells.iter().map(|(cell, bytes)| (cell.step(), *bytes)).collect::<Vec<_>>(), [(8, 1), (16, 2), (8, 1)]);
    // どこで切れたファイルも読めないか、同じに読める。
    let file = sake_testkit::machine_font("vgaoem.fon").unwrap();
    for len in (0..file.len()).step_by(7) {
        assert!(Raster::parse(&file[..len]).is_none_or(|font| font == oem), "{len}");
    }
}

#[test]
fn the_fonts_of_the_code_page_are_loaded() {
    let (western, japanese) = (sake_testkit::machine_font("vgaoem.fon").unwrap(), sake_testkit::machine_font("vga932.fon").unwrap());
    let fonts: [(&str, &[u8]); 2] = [("VGAOEM.FON", &western), ("vga932.fon", &japanese)];
    for (code_page, stock) in [(CodePage::Western, "vgaoem.fon"), (CodePage::Japanese, "vga932.fon")] {
        let Rasters([oem, system, fixed]) = Rasters::load(fonts.into_iter(), code_page).unwrap();
        assert_eq!(oem, Raster::parse(&sake_testkit::machine_font(stock).unwrap()));
        assert_eq!((system, fixed), (None, None));
    }
    let broken: [(&str, &[u8]); 1] = [("broken.fon", b"MZ")];
    assert_eq!(Rasters::load(broken.into_iter(), CodePage::Western).unwrap_err(), "broken.fon");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// どのバイトの並びも、字ごとの送り幅とバイト数の合計が合い、1 バイトの字の単位の幅は番号の幅と同じ。
    #[test]
    fn steps_and_cells_agree(text: Vec<u8>, unit in 0u16..256, apart: bool, japanese: bool) {
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        let font = read(page, StockRaster::System);
        if let Ok(cells) = font.cells(&text) {
            prop_assert_eq!(cells.iter().map(|(_, bytes)| bytes).sum::<usize>(), text.len());
            let steps = font.steps(&text, false);
            prop_assert_eq!(steps.ok(), Some(cells.iter().map(|(cell, bytes)| (cell.step(), *bytes)).collect::<Vec<_>>()));
        }
        prop_assert_eq!(font.doubles(), japanese);
        prop_assert_eq!(font.is_western_system(), !japanese);
        if let (Ok(step), Some(width)) = (font.unit_step(unit, apart), font.unit_width(unit)) {
            prop_assert_eq!(step, i64::from(width));
        }
        if let Some(step) = font.code_step(u32::from(unit)) {
            prop_assert!(step <= 32);
        }
        prop_assert!(font.wide_chars(page).is_some());
        let loaded = Rasters::default();
        prop_assert!(loaded.found().next().is_none());
    }

    /// 像の無いファイルからは、つないだ字の点は出ない。
    #[test]
    fn a_linked_letter_needs_ms_gothic(code: u16, ascent in 0i64..64) {
        prop_assert!(linked(&[], code, ascent).is_none());
        let files = msgothic();
        if let Some(dots) = linked(&files, code, ascent) {
            prop_assert!(dots.iter().all(|(x, _)| x.abs() < 64));
        }
    }

    /// でたらめなファイルは、読めなければその名前を返し、読めたものは標準のフォントの名前でなければ覚えない。
    #[test]
    fn unreadable_files_are_named(bytes: Vec<u8>, japanese: bool) {
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        let loaded = Rasters::load([("other.fon", bytes.as_slice())].into_iter(), page);
        prop_assert!(loaded.map_or_else(|name| name == "other.fon", |fonts| fonts.found().next().is_none()));
    }
}
