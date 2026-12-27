//! 描く先の画素の値を行のまま出し入れする口 (opengl32 が自分で描いた面を、DIB やウィンドウに置く。gdiplus は
//! DC やウィンドウの画素を借りて塗る)。
//!
//! 行は opengl32 の数え方で数える: DIB は (上から並ぶものも) メモリの順、他は下から。

use sake_num::{Absent, OrAbsent};
use core::ops::Range;

use super::{Area, Pixels, band_of, source_target, paint, read_target_band, write_band};
use super::{DcState, Target, canvas, stopped, undrawable, unsupported};
use crate::api::dc_ref_of;
use sake::end::End;
use sake::guest::host_len;
use sake::win::ctx::Ctx;
use sake_geom::{Point, Size};
use crate::surface::{Band, Depth};
use crate::windowed::Pane;
use crate::{Format, Gdi, Hgdi};
use sake::win::args::Hwnd;
use sake_raster::gdi::region::Region;
use sake::win::state;
use crate::Surface;

/// 画素 `pixels` の、opengl32 の数える行 `rows` の、上から数えた行の続きと、逆の順か。
///
/// # 契約
/// - 後: 面の中の行だけ。上から並ぶ DIB はそのまま、他は裏返す @test(sake::guests gldib::the_default_host_matches_windows)
fn placed(pixels: &Pixels, rows: Range<u32>) -> (Range<u32>, bool) {
    let height = pixels.layout().height();
    let (start, end) = (rows.start.min(height), rows.end.min(height));
    let kept = match pixels {
        Pixels::Guest(dib) => dib.layout.top_down(),
        Pixels::Window { .. } | Pixels::Device { .. } | Pixels::Nowhere { .. } => false,
    };
    if kept { (start..end, false) } else { (height.saturating_sub(end)..height.saturating_sub(start), true) }
}

/// DC `dc` の描く先の、行 `rows` の画素の値。
///
/// # 契約
/// - 拒む: [`source_target`] の拒む DC、読めない画素なら `End`
/// - 後: 行の順の、左からの画素の値。面の外の行は無い @test(sake::guests gldib::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, Range<u32>) -> Result<Vec<Vec<u32>>, End>)]
pub fn raw_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, rows: Range<u32>) -> Result<Vec<Vec<u32>>, End> {
    let pixels = source_target(ctx, api, dc.0)?.pixels;
    let width = pixels.layout().width();
    let (rows, reversed) = placed(&pixels, rows);
    if rows.is_empty() || width == 0 {
        return Ok(Vec::new());
    }
    let band = band_of(&pixels, Area { left: 0, top: i64::from(rows.start), right: i64::from(width), bottom: i64::from(rows.end) })?;
    let bytes = read_target_band(ctx, &pixels, band)?;
    let mut lines = Vec::new();
    for y in rows {
        let mut row = Vec::new();
        band.read_row(&bytes, y, 0..width, &mut row).ok_or(state("帯の外の画素"))?;
        lines.push(row);
    }
    if reversed {
        lines.reverse();
    }
    Ok(lines)
}

/// DC `dc` の描く先の、行 `first` からの行を、画素の値 `lines` にする。
///
/// # 契約
/// - 拒む: [`source_target`] の拒む DC、読み書きできない画素なら `End`
/// - 後: 面の中の、値のある画素だけがその値になる @test(sake::guests gldib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, u32, &[Vec<u32>]) -> Result<(), End>)]
pub fn put_raw_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, first: u32, lines: &[Vec<u32>]) -> Result<(), End> {
    let pixels = source_target(ctx, api, dc.0)?.pixels;
    let width = pixels.layout().width();
    let last = lines.iter().fold(first, |last, _| last.saturating_add(1));
    let (rows, reversed) = placed(&pixels, first..last);
    if rows.is_empty() || width == 0 {
        return Ok(());
    }
    // 面の外にはみ出した行は、`lines` の終わりにある。
    let mut inside: Vec<_> = rows.clone().zip(lines).map(|(_, line)| line).collect();
    if reversed {
        inside.reverse();
    }
    let mut values = inside.into_iter().flat_map(|line| (0..width).zip(line.iter().copied().map(Some).chain(core::iter::repeat(None))).map(|(_, value)| value));
    let area = Area { left: 0, top: i64::from(rows.start), right: i64::from(width), bottom: i64::from(rows.end) };
    paint(ctx, &pixels, area, |_, _, held| Ok(values.next().flatten().absent(Absent::PastEnd, held)))
}

/// 別の DLL が画素を借りて描く先。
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

/// 描く先 `sheet` を借りる。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC なら `End`
/// - 後: 画素と、面を DC のシステムの領域と clip (ウィンドウなら描ける所) で切った領域 @test(sake::guests gdipddb::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, Sheet) -> Result<Lent, End>)]
pub fn lend(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, sheet: Sheet) -> Result<Lent, End> {
    match sheet {
        Sheet::Dc(dc) => own_draw_target(ctx, api, dc_ref_of(ctx.dll(), api, dc.0)?).map(|target| Lent { pixels: target.pixels, clip: target.clip }),
        Sheet::Client(window) => {
            let windows = &ctx.dll().windows;
            let pane = Pane::Client(window);
            let mut clip = Region::rect(windows.area(pane));
            if let Some(seen) = windows.seen(window) {
                clip = clip.intersect_region(seen);
            }
            Ok(Lent { pixels: Pixels::Window { pane, layout: windows.layout(pane) }, clip })
        }
    }
}

/// DC `dc` にプログラムが選んでいる切り抜きの、重ならない矩形。選んでいないか DC でなければ無い。
///
/// # 契約
/// - 後: 装置の座標の長方形 @test(sake::guests gdipvis::the_default_host_matches_windows)
#[must_use]
pub fn program_clip(gdi: &Gdi, dc: Hgdi) -> Option<&[Area]> {
    gdi.dc_ref(dc)?.clip.as_ref().map(|held| held.points().areas())
}

/// [`lend`] と同じに借りるが、DC にプログラムが選んでいる切り抜きでは切らない。
///
/// # 契約
/// - 拒む: [`lend`] の拒むもの
/// - 後: DC は切り抜きを選んでいないときの [`lend`] の答え、ウィンドウは [`lend`] の答え @test(sake::guests gdipvis::the_default_host_matches_windows)
pub fn lend_unclipped(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, sheet: Sheet) -> Result<Lent, End> {
    match sheet {
        Sheet::Dc(dc) => {
            let mut current = dc_ref_of(ctx.dll(), api, dc.0)?.clone();
            current.clip = None;
            own_draw_target(ctx, api, &current).map(|target| Lent { pixels: target.pixels, clip: target.clip })
        }
        Sheet::Client(_) => lend(ctx, api, sheet),
    }
}

/// 描く先 `sheet` がウィンドウのクライアント域なら、その大きさ。
///
/// # 契約
/// - 拒む: ウィンドウでない描く先は `None`
/// - 後: 見えていないウィンドウでも [`crate::windowed::Windows::client_extent`] の答え @test(sake::guests gdipvis::the_default_host_matches_windows)
#[must_use]
pub fn client_extent(gdi: &Gdi, sheet: Sheet) -> Option<Size<u32>> {
    let window = match sheet {
        Sheet::Client(window) => window,
        Sheet::Dc(dc) => match gdi.dc_ref(dc)?.surface() {
            Surface::Window(window) => window,
            Surface::Bitmap(_) | Surface::Screen | Surface::Frame(_) => return None,
        },
    };
    gdi.windows.client_extent(window)
}

impl Lent {
    /// 面の行 `rows` の帯。画素が無ければ `None`。
    fn band(&self, rows: &Range<u32>) -> Result<Option<Band>, End> {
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

    /// 面の行 `rows` の画素の値を、上の行から、行の中は左から並べたもの。
    ///
    /// # 契約
    /// - 前: `rows` は面の中
    /// - 拒む: 読めない画素なら `End`
    /// - 後: 幅 × 行の数の画素の値 @test(sake::guests gdipddb::the_default_host_matches_windows)
    /// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Ctx<Gdi>, Range<u32>) -> Result<Vec<u32>, End>)]
    pub fn read(&self, ctx: &mut Ctx<'_, '_, Gdi>, rows: Range<u32>) -> Result<Vec<u32>, End> {
        let mut values = Vec::new();
        let Some(band) = self.band(&rows)? else { return Ok(values) };
        let width = self.size().width;
        let bytes = read_target_band(ctx, &self.pixels, band)?;
        let mut row = Vec::new();
        for y in rows {
            band.read_row(&bytes, y, 0..width, &mut row).ok_or(state("帯の外の画素"))?;
            values.extend_from_slice(&row);
        }
        Ok(values)
    }

    /// 面の行 `rows` を、[`Lent::read`] の並びの値 `values` にする。
    ///
    /// # 契約
    /// - 前: `rows` は面の中で、`values` は幅 × 行の数
    /// - 拒む: 読み書きできない画素なら `End`
    /// - 後: 行の画素がその値になる @test(sake::guests gdipddb::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Ctx<Gdi>, Range<u32>, &[u32]) -> Result<(), End>)]
    pub fn write(&self, ctx: &mut Ctx<'_, '_, Gdi>, rows: Range<u32>, values: &[u32]) -> Result<(), End> {
        let Some(band) = self.band(&rows)? else { return Ok(()) };
        let width = self.size().width;
        let mut bytes = read_target_band(ctx, &self.pixels, band)?;
        let mut lines = values.chunks_exact(host_len(width));
        for y in rows {
            let row = lines.next().ok_or(state("帯より少ない画素"))?;
            band.write_row(&mut bytes, Point { x: 0, y }, row).ok_or(state("帯の外の画素"))?;
        }
        write_band(ctx, &self.pixels, band, &bytes)
    }
}

/// [`draw_target`] の、親の面を借りる子の DC も自分のクライアントの面を貸すもの ([`canvas::own_target`])。装置の座標をそのまま画素の
/// 座標にする、他の DLL へ面を貸すときのためのもの。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC なら `End`
/// - 後: [`canvas::own_target`] の答え @test(sake::guests gdipvis::the_default_host_matches_windows)
fn own_draw_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, current: &DcState) -> Result<Target, End> {
    if let Some(case) = undrawable(current) {
        return Err(unsupported(api, case));
    }
    canvas::own_target(ctx.dll(), current).map_err(|halt| stopped(api, halt))
}
