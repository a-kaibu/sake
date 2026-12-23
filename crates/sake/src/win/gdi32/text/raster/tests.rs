//! 点の文字のフォントのファイルの読み方を、scripts/ci/fonts.sh の置く .fon で確かめる。

use super::{Cell, Raster, Rasters, StockRaster, is_raster};
use crate::end::{End, Unsupported};
use crate::run::{CodePage, MachineFont};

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
    let columns: std::collections::BTreeSet<i64> = bar.lit.iter().map(|(column, _)| *column).collect();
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
    let fonts = [MachineFont { name: "VGAOEM.FON", bytes: &western }, MachineFont { name: "vga932.fon", bytes: &japanese }, MachineFont { name: "a.ttc", bytes: b"other" }];
    assert_eq!(fonts.map(|font| is_raster(&font)), [true, true, false]);
    for (code_page, stock) in [(CodePage::Western, "vgaoem.fon"), (CodePage::Japanese, "vga932.fon")] {
        let Rasters([oem, system, fixed]) = Rasters::load(&fonts, code_page).unwrap();
        assert_eq!(oem, Raster::parse(&sake_testkit::machine_font(stock).unwrap()));
        assert_eq!((system, fixed), (None, None));
    }
    let broken = [MachineFont { name: "broken.fon", bytes: b"MZ" }];
    let refused = Rasters::load(&broken, CodePage::Western).unwrap_err();
    assert!(matches!(&refused, End::Unsupported(Unsupported::MachineFont(name)) if name == "broken.fon"), "{refused:?}");
}
