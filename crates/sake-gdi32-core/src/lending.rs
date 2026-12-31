//! 別の DLL (GDI+) に、DC やウィンドウの描く画素を貸す。行の画素の値のまま出し入れする。

use core::ops::Range;

use sake_geom::{Point, Size};
use sake_raster::gdi::region::Region;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::canvas::{self, Canvas, Pixels, Target, band_of, own_target, undrawable};
use crate::cases::Gdi32Case;
use crate::clipping::Table;
use crate::dc::Hgdi;
use crate::state::{DcState, Format};
use crate::surface::{Area, Band, Depth};
use crate::windowed::Pane;

#[cfg(test)]
mod tests;

/// 借りる描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sheet {
    /// DC の描く画素。
    Dc(Hgdi),
    /// ウィンドウのクライアント域。
    Client(Hwnd),
}

/// 借りた描く先: 画素と、塗ってよい所。
pub struct Lent {
    pixels: Pixels,
    clip: Region,
}

const fn broken(what: &'static str) -> Halt {
    Halt::Broken(sake_core::end::Broken::State(what))
}

/// 描く先 `sheet` を借りる。
///
/// # Errors
///
/// DC でない、描けない DC。
///
/// # 契約
/// - 後: 画素と、面を DC のシステムの領域と clip (ウィンドウなら描ける所) で切った領域 @test(sake::guests gdipddb::the_default_host_matches_windows) @test(sake_gdi32_core::lending::tests::a_lent_surface_keeps_what_is_written)
pub fn lend(table: &dyn Table, sheet: Sheet) -> Result<Lent, Halt> {
    match sheet {
        Sheet::Dc(dc) => drawn_on(table, held(table, dc)?),
        Sheet::Client(window) => {
            let windows = table.windows();
            let pane = Pane::Client(window);
            let mut clip = Region::rect(windows.area(pane));
            if let Some(seen) = windows.seen(window) {
                clip = clip.intersect_region(seen);
            }
            Ok(Lent { pixels: Pixels::Window { pane, layout: windows.layout(pane) }, clip })
        }
    }
}

/// [`lend`] と同じに借りるが、DC にプログラムが選んでいる切り抜きでは切らない。
///
/// # Errors
///
/// [`lend`] の拒むもの。
///
/// # 契約
/// - 後: DC は切り抜きを選んでいないときの [`lend`] の答え、ウィンドウは [`lend`] の答え @test(sake::guests gdipvis::the_default_host_matches_windows) @test(sake_gdi32_core::lending::tests::a_lent_surface_keeps_what_is_written)
pub fn lend_unclipped(table: &dyn Table, sheet: Sheet) -> Result<Lent, Halt> {
    match sheet {
        Sheet::Dc(dc) => {
            let mut current = held(table, dc)?.clone();
            current.clip = None;
            current.meta = None;
            drawn_on(table, &current)
        }
        Sheet::Client(_) => lend(table, sheet),
    }
}

/// 描く先 `sheet` がウィンドウのクライアント域なら、その大きさ。見えていないウィンドウも答える。
///
/// # 契約
/// - 後: ウィンドウとウィンドウの DC は [`crate::windowed::WindowSurfaces::client_extent`]、他は無い @test(sake::guests gdipvis::the_default_host_matches_windows) @test(sake_gdi32_core::lending::tests::a_lent_surface_keeps_what_is_written)
#[must_use]
pub fn client_extent(table: &dyn Table, sheet: Sheet) -> Option<Size<u32>> {
    let window = match sheet {
        Sheet::Client(window) => window,
        Sheet::Dc(dc) => match table.dc(dc)?.surface() {
            crate::state::Surface::Window(window) => window,
            crate::state::Surface::Bitmap(_) | crate::state::Surface::Screen | crate::state::Surface::Frame(_) => return None,
        },
    };
    table.windows().client_extent(window)
}

fn held(table: &dyn Table, dc: Hgdi) -> Result<&DcState, Halt> {
    table.dc(dc).ok_or_else(|| Halt::Refused(Gdi32Case::NotDc.into()))
}

/// 装置の座標をそのまま画素の座標にする描く先。親の面を借りる子の DC も自分のクライアントの面。
fn drawn_on(table: &dyn Table, current: &DcState) -> Result<Lent, Halt> {
    if let Some(case) = undrawable(current, table.standard_space()) {
        return Err(Halt::Refused(case.into()));
    }
    let canvas: &dyn Canvas = table;
    let Target { pixels, clip, .. } = own_target(canvas, current)?;
    Ok(Lent { pixels, clip })
}

impl Lent {
    /// 面の行 `rows` の帯。画素が無ければ `None`。
    fn band(&self, rows: &Range<u32>) -> Result<Option<Band>, Halt> {
        let width = self.size().width;
        if rows.is_empty() || width == 0 {
            return Ok(None);
        }
        band_of(&self.pixels, Area { left: 0, top: i64::from(rows.start), right: i64::from(width), bottom: i64::from(rows.end) }).map(Some)
    }

    /// 面の (幅, 高さ)。
    #[must_use]
    pub const fn size(&self) -> Size<u32> {
        let layout = self.pixels.layout();
        Size { width: layout.width(), height: layout.height() }
    }

    /// 画素が装置のもの (ウィンドウか装置のビットマップ) か。DIB でも既定のビットマップでもない。
    #[must_use]
    pub const fn on_device(&self) -> bool {
        matches!(self.pixels, Pixels::Window { .. } | Pixels::Device { .. })
    }

    /// 画素が 32 ビットの色か。
    #[must_use]
    pub fn colored(&self) -> bool {
        match &self.pixels {
            Pixels::Guest(dib) => dib.layout.depth() == Depth::Rgb32,
            Pixels::Window { layout, .. } => layout.depth() == Depth::Rgb32,
            Pixels::Device { format, .. } => *format != Format::Mono,
            Pixels::Nowhere { .. } => false,
        }
    }

    /// 塗ってよい所の、重ならない矩形。
    #[must_use]
    pub fn clip(&self) -> &[Area] {
        self.clip.areas()
    }

    /// 面の行 `rows` の画素の値を、上の行から、行の中は左から並べたもの。`rows` は面の中。
    ///
    /// # Errors
    ///
    /// 読めない画素。
    ///
    /// # 契約
    /// - 後: 幅 × 行の数の画素の値 @test(sake::guests gdipddb::the_default_host_matches_windows) @test(sake_gdi32_core::lending::tests::a_lent_surface_keeps_what_is_written)
    pub fn read(&self, canvas: &mut dyn Canvas, guest: &mut Guest<'_>, rows: Range<u32>) -> Result<Vec<u32>, Halt> {
        let mut values = Vec::new();
        let Some(band) = self.band(&rows)? else { return Ok(values) };
        let width = self.size().width;
        let bytes = canvas::read(canvas, guest, &self.pixels, band)?;
        let mut row = Vec::new();
        for y in rows {
            band.read_row(&bytes, y, 0..width, &mut row).ok_or(broken("帯の外の画素"))?;
            values.extend_from_slice(&row);
        }
        Ok(values)
    }

    /// 面の行 `rows` を、[`Lent::read`] の並びの値 `values` にする。`rows` は面の中で、`values` は幅 × 行の数。
    ///
    /// # Errors
    ///
    /// 読み書きできない画素。
    ///
    /// # 契約
    /// - 後: 行の画素がその値になる @test(sake::guests gdipddb::the_default_host_matches_windows) @test(sake_gdi32_core::lending::tests::a_lent_surface_keeps_what_is_written)
    pub fn write(&self, canvas: &mut dyn Canvas, guest: &mut Guest<'_>, rows: Range<u32>, values: &[u32]) -> Result<(), Halt> {
        let Some(band) = self.band(&rows)? else { return Ok(()) };
        let width = self.size().width;
        let mut bytes = canvas::read(canvas, guest, &self.pixels, band)?;
        let mut lines = values.chunks_exact(sake_num::host_len(width));
        for y in rows {
            let row = lines.next().ok_or(broken("帯より少ない画素"))?;
            band.write_row(&mut bytes, Point { x: 0, y }, row).ok_or(broken("帯の外の画素"))?;
        }
        canvas::write(canvas, guest, &self.pixels, band, &bytes)
    }
}
