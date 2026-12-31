//! 原点と clip の状態を使う: クリップ領域の関数の借りるもの・GdiFlush と背景の消去。

use sake_gdi32_core::outline::lines::{Recorder, Recording};
use sake_raster::geom::Point;
use sake_gdi32_core::clipping::{self, Clipping};
use sake_gdi32_core::windowed::WindowSurfaces;
use super::*;
use sake_gdi32_core::drawing::Drawing;
use sake::win::ctx::Ctx;
use crate::Gdi;

/// クリップ領域の関数の借りるもの。
pub(crate) fn clipping<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Clipping<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Clipping { table: gdi, guest: sake::win::step::Guest::new(env, process) }
}

/// 描く関数の借りるもの。
pub(crate) fn drawing_lent<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Drawing<'a> {
    let (process, bits) = (ctx.core().process, crate::mapping::bits(ctx));
    let (gdi, _, _, env) = ctx.layers();
    Drawing { table: gdi, guest: sake::win::step::Guest::new(env, process), bits }
}

impl sake_gdi32_core::letter::Screen for Gdi {
    fn system_fonts(&self) -> &[crate::text::sysface::FontFile] {
        &self.system
    }
}

impl clipping::Table for Gdi {
    fn dc(&self, dc: Hgdi) -> Option<&DcState> {
        self.dc_ref(dc)
    }

    fn dc_mut(&mut self, dc: Hgdi) -> Option<&mut DcState> {
        self.dc_state_mut(dc)
    }

    fn windows(&self) -> &WindowSurfaces {
        &self.windows
    }

    fn standard_space(&self) -> Hgdi {
        crate::dcattr::default_color_space()
    }

    fn halftone_palette(&self, handle: Hgdi) -> bool {
        Gdi::halftone_palette(self, handle)
    }
}

/// クラスのブラシ (WNDCLASS の hbrBackground の 0 でない値)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassBrush {
    /// ブラシのハンドル。
    Handle(u32),
    /// システムの色の番号 + 1 の表す色。
    Color(Rgb),
}

/// DefWindowProcA の WM_ERASEBKGND: クラスのブラシ `brush` で、DC `dc` のクライアントの全体 (`width` × `height`、論理の
/// 座標の左上から) を塗る (PATCOPY。FillRect と同じ)。
///
/// # 契約
/// - 拒む: DC でない、ブラシでないハンドル、`fill` の拒むものは `End`
/// - 後: クライアントの全体を装置の座標にし、DC の切り抜きの内をブラシで PATCOPY する @test(sake::guests showframed::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `fill` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, ClassBrush, Size<i32>) -> Result<(), End>)]
pub fn erase_background(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, brush: ClassBrush, Size { width, height }: Size<i32>) -> Result<(), End> {
    const API: &str = "DefWindowProcA";
    let target = draw_target(ctx, API, dc)?;
    let brush = match brush {
        ClassBrush::Handle(brush) => ctx.dll().brush_on(&target.dc, Hgdi(brush)),
        ClassBrush::Color(color) => Some(Brush::Solid(ColorRef::of(color))),
    }
    .ok_or(unsupported(API, Gdi32Case::ClassBrushNotBrush))?;
    let [(x0, y0), (x1, y1)] = target.dc.shift(API)?.points([(0, 0), (width, height)]);
    fill(ctx, API, &target, Area { left: x0, top: y0, right: x1, bottom: y1 }, brush, PATCOPY)
}

/// `LineTo` の借りるもの: メタファイルへ記録できる表と、ゲストのメモリ。
pub(crate) fn recording<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Recording<'a> {
    let (process, bits) = (ctx.core().process, crate::mapping::bits(ctx));
    let (gdi, _, _, env) = ctx.layers();
    Recording { table: gdi, guest: sake::win::step::Guest::new(env, process), bits }
}

impl Recorder for Gdi {
    fn record_line_to(&mut self, dc: Hgdi, to: Point<i32>) -> bool {
        let Some(recording) = crate::metafile::recording_mut(self, dc.0) else { return false };
        recording.drawing_mut().line_to(to);
        true
    }
}
