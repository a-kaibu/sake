//! guest/spi.golden・spiw.golden から build.rs が作る表と、そこから引く構造と作業の領域。

use sake_geom::Size;
use sake_host::screen::Screen;
use sake_winapi::encoding::Encoding;
use sake_raster::geom::Rect;
use sake_winapi::error::WinError;

use crate::cascade::Area;
use crate::mapping::extent;

/// 単純な操作の測った結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Simple {
    /// 操作 (SPI_GET*)。
    pub(super) action: u32,
    /// TRUE を返すか。
    pub(super) ok: bool,
    /// 最後のエラー (`None` は変えない)。
    pub(super) error: Option<WinError>,
    /// 出力先の先頭から書く語。
    pub(super) words: &'static [u32],
}

include!(concat!(env!("OUT_DIR"), "/spi_table.rs"));

/// SPI_GETWORKAREA。
pub(super) const WORK_AREA: u32 = 0x30;

/// 1280x720 の画面の作業の領域 (guest/screenhd.golden の work)。
const HD_WORK_AREA: [u32; 4] = [0, 0, 1280, 672];
/// 800x600 の画面の作業の領域 (guest/screen800.golden の work)。
const SVGA_WORK_AREA: [u32; 4] = [0, 0, 800, 552];

/// 画面 `screen` の作業の領域の語 (SPI_GETWORKAREA の測った RECT)。
///
/// # 契約
/// - 拒む: 表に SPI_GETWORKAREA の行が無ければ `None`
/// - 後: 測った 4 語 @test(sake::translated guest::spi::the_translated_run_matches_windows) @test(sake::guests screenhd::the_default_host_matches_windows)
pub(super) fn work_words(screen: Screen) -> Option<&'static [u32]> {
    match screen {
        Screen::Xga => Some(SPI_SIMPLE.iter().find(|simple| simple.action == WORK_AREA)?.words),
        Screen::Svga => Some(&SVGA_WORK_AREA),
        Screen::Hd => Some(&HD_WORK_AREA),
        // 640x480 の作業の領域は測っていない。
        Screen::Vga => None,
    }
}

/// 画面 `screen` の作業の領域 (GetMonitorInfoA の rcWork も同じ)。
///
/// # 契約
/// - 拒む: 測った語が 4 つでなければ `None`
/// - 後: [`work_words`] の RECT @test(sake::translated guest::monitors::the_translated_run_matches_windows)
#[must_use]
pub fn work_area(screen: Screen) -> Option<Rect<i32>> {
    let words = work_words(screen)?;
    if words.len() != 4 {
        return None;
    }
    let word = |at: usize| words.get(at).map(|word| word.cast_signed());
    Some(Rect { left: word(0)?, top: word(1)?, right: word(2)?, bottom: word(3)? })
}
/// 画面 `screen` と作業の領域の大きさ ([`work_area`] の無い画面は `None`)。
#[must_use]
pub fn area(screen: Screen) -> Option<Area> {
    let work = work_area(screen)?;
    let Size { width, height } = screen.size();
    Some(Area { screen: Size { width, height }, work: Size { width: extent(work).width, height: extent(work).height } })
}

/// NONCLIENTMETRICS と、A 版と W 版で違う大きさの構造。
pub struct Structures {
    /// 今の NONCLIENTMETRICS の中身 (cbSize を含む)。
    pub nonclient: &'static [u32],
    /// LOGFONT の大きさ (バイト)。
    pub font_size: u32,
    /// SPI_GETICONTITLELOGFONT の中身。
    pub icon_title_font: &'static [u32],
    /// ICONMETRICS の中身 (cbSize を含む)。
    pub icon_metrics: &'static [u32],
}

/// 版ごとの構造。
///
/// # 契約
/// - 後: A 版は guest/spi.golden、W 版は guest/spiw.golden の構造 @test(the_structures_start_with_their_own_size) @test(sake::guests spiw::the_default_host_matches_windows)
#[must_use]
pub const fn structures(encoding: Encoding) -> Structures {
    match encoding {
        Encoding::Ansi => Structures { nonclient: &NONCLIENT_METRICS, font_size: 60, icon_title_font: &ICON_TITLE_FONT, icon_metrics: &ICON_METRICS },
        Encoding::Wide => Structures { nonclient: &NONCLIENT_METRICS_W, font_size: 92, icon_title_font: &ICON_TITLE_FONT_W, icon_metrics: &ICON_METRICS_W },
    }
}

