//! 点の文字のフォント (C:\Windows\Fonts の .fon)。標準のフォントの OEM_FIXED_FONT・SYSTEM_FONT・SYSTEM_FIXED_FONT の字を読む。
//!
//! .fon は 16 ビットの Windows の実行ファイル (NE) で、RT_FONT の資源が一つの大きさのフォント (FNT)。形は Microsoft の「Font-File Format」
//! (Windows 3.x の版 0x200) に従う: 118 バイトの見出し、文字ごとの幅と像の位置の表、像。像は 8 画素の幅の列ごとに、上の行から並ぶ。

use sake_win16::ne::{Id, parse as parse_module};

use crate::run::{CodePage, MachineFont};

/// 資源の種類 RT_FONT。
const FONT: u16 = 8;
/// 読む FNT の版 (Windows 2.x と 3.x の点の文字)。
const VERSION: u16 = 0x200;
/// 文字の表の始まり。
const TABLE: usize = 118;
/// 文字の表の一行のバイト数 (幅と像の位置)。
const ROW: usize = 4;

/// 点の文字の標準のフォント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum StockRaster {
    /// OEM_FIXED_FONT。
    Oem,
    /// SYSTEM_FONT。
    System,
    /// SYSTEM_FIXED_FONT。
    Fixed,
}

impl StockRaster {
    /// 全て。
    const ALL: [StockRaster; 3] = [StockRaster::Oem, StockRaster::System, StockRaster::Fixed];

    /// GetStockObject の番号。
    ///
    /// # 契約
    /// - 後: OEM_FIXED_FONT 10・SYSTEM_FONT 13・SYSTEM_FIXED_FONT 16 @test(sake::guests stockfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn index(self) -> u32 {
        match self {
            StockRaster::Oem => 10,
            StockRaster::System => 13,
            StockRaster::Fixed => 16,
        }
    }

    /// 96 dpi の画面の `code_page` の Windows が使うファイル (HKLM\SYSTEM\CurrentControlSet\Hardware Profiles の Software\Fonts の値)。
    ///
    /// # 契約
    /// - 後: 日本語版は vga932・jvgasys・jvgafix、西欧の版は vgaoem・vgasys・vgafix @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self, CodePage) -> &str)]
    const fn file(self, code_page: CodePage) -> &'static str {
        match (code_page, self) {
            (CodePage::Japanese, StockRaster::Oem) => "vga932.fon",
            (CodePage::Japanese, StockRaster::System) => "jvgasys.fon",
            (CodePage::Japanese, StockRaster::Fixed) => "jvgafix.fon",
            (CodePage::Western, StockRaster::Oem) => "vgaoem.fon",
            (CodePage::Western, StockRaster::System) => "vgasys.fon",
            (CodePage::Western, StockRaster::Fixed) => "vgafix.fon",
        }
    }
}
