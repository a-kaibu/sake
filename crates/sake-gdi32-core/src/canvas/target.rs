//! DC の描く先: 画素の置き場所と、面の全体をシステムの領域と clip で切った領域。

use sake_core::end::Broken;
use sake_raster::geom::Size;
use sake_winapi::step::Halt;

use super::Canvas;
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::paint::top_down;
use crate::state::{Bitmap, DcState, Device, Dib, Format, Narrowing, Surface};
use crate::surface::{Area, Depth, Held, Layout, Quad, Region};
use crate::windowed::{Pane, WindowSurfaces};

/// LAYOUT_BITMAPORIENTATIONPRESERVED。
const KEEP_BITMAPS: u32 = 8;
/// ICM_ON。
const ICM_ON: u32 = 2;

/// 画素の置き場所: ゲストのメモリの DIB か、ウィンドウの面 (sake の中の 32 ビットの上から下への行) か、装置のビットマップ
/// (32 ビットの上から下への行として読み書きする) か、描いても何も残らない既定の 1x1 のビットマップ (並びは 1x1 の 32 ビット)。
#[derive(Clone, Debug)]
pub enum Pixels {
    /// DIB セクション。
    Guest(Dib),
    /// ウィンドウの面。
    Window {
        /// ウィンドウの部分。
        pane: Pane,
        /// 面の並び。
        layout: Layout,
    },
    /// 装置のビットマップ。
    Device {
        /// ビットマップ。
        bitmap: Hgdi,
        /// 読み書きする並び。
        layout: Layout,
        /// 形式。
        format: Format,
    },
    /// 既定の 1x1 のビットマップ。
    Nowhere {
        /// 並び。
        layout: Layout,
    },
}

impl Pixels {
    /// 画素の並び。
    #[must_use]
    pub const fn layout(&self) -> Layout {
        match self {
            Pixels::Guest(dib) => dib.layout,
            Pixels::Window { layout, .. } | Pixels::Device { layout, .. } | Pixels::Nowhere { layout } => *layout,
        }
    }

    /// DIB の色表。他の置き場所は空。
    #[must_use]
    pub fn palette(&self) -> &[Quad] {
        match self {
            Pixels::Guest(dib) => &dib.palette,
            Pixels::Window { .. } | Pixels::Device { .. } | Pixels::Nowhere { .. } => &[],
        }
    }
}

/// 描く先: DC の状態 (領域とパスを除く)、画素、描ける領域。
#[derive(Debug)]
pub struct Target {
    /// DC の状態。
    pub dc: DcState,
    /// 画素。
    pub pixels: Pixels,
    /// 描ける領域。
    pub clip: Region,
    /// DC の装置の座標に足すと面の座標になる量 (親の面を借りる子の DC のほかは 0)。
    pub by: sake_geom::Point<i32>,
}

/// DC の状態が、画素への効き目を測っていない描画の設定か。
///
/// `LAYOUT_BITMAPORIENTATIONPRESERVED` 以外の向きのビットがあれば `MirroredLayout`、色の管理が ON で標準でない色空間
/// (`standard` でない) なら `ManagedColors`。
#[must_use]
pub fn undrawable(dc: &DcState, standard: Hgdi) -> Option<Gdi32Case> {
    let attributes = &dc.attributes;
    if attributes.layout() & !KEEP_BITMAPS != 0 {
        return Some(Gdi32Case::MirroredLayout);
    }
    (attributes.icm() == ICM_ON && attributes.color_space() != standard).then_some(Gdi32Case::ManagedColors)
}

/// 内部の不変条件の違反。
pub(super) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 装置のビットマップの画素の置き場所 (32 ビットの上から下への行)。
///
/// # Errors
///
/// 並びを作れない大きさ。
pub fn device_pixels(bitmap: Hgdi, device: &Device) -> Result<Pixels, Halt> {
    let size = top_down(Size { width: device.width, height: device.height }).ok_or(broken("装置のビットマップの高さ"))?;
    let layout = Layout::new(size, Depth::Rgb32).ok_or(broken("装置のビットマップの並び"))?;
    Ok(Pixels::Device { bitmap, layout, format: device.format })
}

/// 面の全体 `bounds` を DC のシステムの領域、ウィンドウの描ける所 (追う DC だけ)、アプリの clip で切った領域。
#[must_use]
pub fn clipped(surfaces: &WindowSurfaces, dc: &DcState, bounds: Area) -> Region {
    let mut clip = Region::rect(bounds);
    let seen = match (dc.narrowing, dc.surface()) {
        (Narrowing::Follows, Surface::Window(hwnd)) => surfaces.seen(hwnd),
        (_, Surface::Frame(hwnd)) => surfaces.shaped(hwnd),
        (Narrowing::Follows | Narrowing::Fixed, _) => None,
    };
    for limit in dc.system.iter().chain(seen).chain(dc.clip.as_ref().map(Held::points)).chain(dc.meta.as_ref().map(Held::points)) {
        clip = clip.intersect_region(limit);
    }
    clip
}

/// 状態 `current` の DC が描く先。既定の 1x1 のビットマップを選んだ DC なら、描ける領域は空 (Windows 実機
/// guest/defdraw.golden: 描く関数は成功し、画素は変わらない)。
///
/// # Errors
///
/// 画面の DC。
pub fn target(canvas: &dyn Canvas, current: &DcState) -> Result<Target, Halt> {
    let surfaces = canvas.surfaces();
    if let (Narrowing::Follows, Surface::Window(hwnd)) = (current.narrowing, current.surface())
        && let Some(borrowing) = surfaces.borrowing(hwnd)
    {
        let pane = Pane::Client(borrowing.into);
        let clip = WindowSurfaces::moved_to_lender(borrowing, &clipped(surfaces, current, surfaces.reach_of(hwnd)));
        let pixels = Pixels::Window { pane, layout: surfaces.layout(pane) };
        return Ok(Target { dc: current.lent(borrowing.into, borrowing.by), pixels, clip, by: borrowing.by });
    }
    own_target(canvas, current)
}

/// [`target`] の、親の面を借りる子の DC も自分のクライアントの面へ描くもの。DC の装置の座標をそのまま画素の座標として使う呼び出し元
/// (GDI+ などへ面を貸すとき) が使う。
///
/// # Errors
///
/// 画面の DC。
pub fn own_target(canvas: &dyn Canvas, current: &DcState) -> Result<Target, Halt> {
    let surfaces = canvas.surfaces();
    let window = |pane: Pane| (Pixels::Window { pane, layout: surfaces.layout(pane) }, surfaces.area(pane));
    let (pixels, bounds) = match current.surface() {
        Surface::Bitmap(bitmap) => {
            let pixels = match canvas.bitmap(bitmap) {
                Some(Bitmap::Device(device)) => device_pixels(bitmap, device)?,
                _ => {
                    if let Some(dib) = canvas.selected_dib(current) {
                        Pixels::Guest(dib.clone())
                    } else {
                        let layout = Layout::new(Size { width: 1, height: -1 }, Depth::Rgb32).ok_or(broken("既定のビットマップの並び"))?;
                        Pixels::Nowhere { layout }
                    }
                }
            };
            let bounds = match pixels {
                Pixels::Nowhere { .. } => Area { left: 0, top: 0, right: 0, bottom: 0 },
                Pixels::Guest(_) | Pixels::Window { .. } | Pixels::Device { .. } => pixels.layout().bounds(),
            };
            (pixels, bounds)
        }
        Surface::Screen => return Err(Halt::Refused(Gdi32Case::DrawToScreenDc.into())),
        Surface::Window(hwnd) => window(Pane::Client(hwnd)),
        Surface::Frame(hwnd) => window(Pane::Whole(hwnd)),
    };
    let clip = clipped(surfaces, current, bounds);
    Ok(Target { dc: current.bare(), pixels, clip, by: sake_geom::Point { x: 0, y: 0 } })
}

/// DC の面の大きさ。描けなくても読める (既定の 1x1 のビットマップでも)。
///
/// # Errors
///
/// 画面の DC。
pub fn surface_bounds(canvas: &dyn Canvas, current: &DcState) -> Result<Area, Halt> {
    let one = Area { left: 0, top: 0, right: 1, bottom: 1 };
    Ok(match current.surface() {
        Surface::Bitmap(bitmap) => match canvas.bitmap(bitmap) {
            Some(Bitmap::Device(device)) => Area { left: 0, top: 0, right: i64::from(device.width), bottom: i64::from(device.height) },
            Some(Bitmap::Dib(dib)) => dib.layout.bounds(),
            Some(Bitmap::Default | Bitmap::Artwork(_)) | None => one,
        },
        Surface::Screen => return Err(Halt::Refused(Gdi32Case::ScreenDc.into())),
        Surface::Window(hwnd) if current.narrowing == Narrowing::Follows => canvas.surfaces().reach_of(hwnd),
        Surface::Window(hwnd) => canvas.surfaces().area(Pane::Client(hwnd)),
        Surface::Frame(hwnd) => canvas.surfaces().area(Pane::Whole(hwnd)),
    })
}
