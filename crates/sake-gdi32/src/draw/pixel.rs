//! ビットマップの描画と、SetPixel・GetPixel の借りるもの。

use sake_raster::geom::{Point, Size};
use crate::cases::Gdi32Case;
use super::*;
use sake_gdi32_core::transfer::{Move, sized_area};
use crate::mapping::bits;
use sake::win::ctx::Ctx;
use crate::Gdi;
use sake_gdi32_core::blt::{self, Source};
pub(super) use sake_gdi32_core::blt::{Mix, Placing};
use sake_gdi32_core::pixels::Pixelwise;

/// 画素を読み書きする関数の借りるもの。
pub(crate) fn pixelwise<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Pixelwise<'a> {
    let (process, bits) = (ctx.core().process, bits(ctx));
    let (gdi, _, _, env) = ctx.layers();
    Pixelwise { table: gdi, guest: sake::win::step::Guest::new(env, process), bits }
}

/// DC の論理の (x, y) へ、DIB のビットマップ `bitmap` の全体をそのまま写す (IPicture::Render の、絵と同じ大きさで
/// 上下を返さない描画)。
///
/// # 契約
/// - 拒む: `target` の拒む DC、DIB でないビットマップ、写す矩形の一部が DC の clip (面の外か DC の clip) で欠ける (Windows で
///   測っていない)、`blit` の拒むものは `End`
/// - 後: 矩形の画素を転送先の形式にして書く @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `blit` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, Point<i32>, Hgdi) -> Result<(), End>)]
pub fn draw_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, Point { x, y }: Point<i32>, bitmap: Hgdi) -> Result<(), End> {
    let target = draw_target(ctx, api, dc)?;
    let Some(Bitmap::Dib(dib)) = ctx.dll().bitmap(bitmap) else {
        return Err(unsupported(api, Gdi32Case::PictureNotDib));
    };
    let source = Pixels::Guest(dib.clone());
    let layout = source.layout();
    let area = area(api, &target.dc, x.cast_unsigned(), y.cast_unsigned(), layout.width(), layout.height())?;
    if target.clip.intersect(area).areas() != [area] {
        return Err(unsupported(api, Gdi32Case::DrawingClippedByDc));
    }
    if matches!(&target.pixels, Pixels::Device { format: Format::Mono, .. }) {
        return Err(unsupported(api, Gdi32Case::MixedMonoAndColorBlt));
    }
    blit(ctx, api, &target, area, Source { pixels: &source, mix: Mix::Same, shift: Move { to: Point { x: area.left, y: area.top }, from: Point { x: 0, y: 0 } }.shift() }, (SRCCOPY, &Pattern::Solid(0)))
}

/// 転送元 `source` から転送先 `target` への転送の、白黒と色の組 ([`blt::mix_of`])。
pub(super) fn mix_of(gdi: &Gdi, api: &'static str, source: &Target, target: &Target) -> Result<Mix, End> {
    blt::mix_of(gdi, source, target).map_err(|halt| stopped(api, halt))
}

/// DC の画素の (x, y) へ、ビットマップ `bitmap` の全体をそのまま写す (像の Static。DC の clip の外は描かない)。
///
/// # 契約
/// - 拒む: `draw_target` の拒む DC、ビットマップでないハンドルと既定の 1 ビットのビットマップ、システムのカーソルの絵、白黒と色の間の転送、`blit` の拒むものは `End`
/// - 後: clip の中の矩形の画素を転送先の形式にして書く @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `blit` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i64, i64), Hgdi) -> Result<(), End>)]
pub(crate) fn copy_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, (x, y): (i64, i64), bitmap: Hgdi) -> Result<(), End> {
    let target = draw_target(ctx, api, dc)?;
    let source = match ctx.dll().bitmap(bitmap) {
        Some(Bitmap::Dib(dib)) => Pixels::Guest(dib.clone()),
        Some(Bitmap::Device(device)) => sake_gdi32_core::canvas::device_pixels(bitmap, device).map_err(|halt| stopped(api, halt))?,
        Some(Bitmap::Artwork(_)) => return Err(unsupported(api, Gdi32Case::ArtworkPixels)),
        Some(Bitmap::Default) | None => return Err(unsupported(api, Gdi32Case::DefaultMonoBitmapSource)),
    };
    let mono = |pixels: &Pixels| matches!(pixels, Pixels::Device { format: Format::Mono, .. });
    if mono(&source) != mono(&target.pixels) {
        return Err(unsupported(api, Gdi32Case::MixedMonoAndColorBlt));
    }
    let Area { right: width, bottom: height, .. } = source.layout().bounds();
    let area = sized_area(Point { x, y }, Size { width, height }).ok_or(state("矩形"))?;
    blit(ctx, api, &target, area, Source { pixels: &source, mix: Mix::Same, shift: Move { to: Point { x, y }, from: Point { x: 0, y: 0 } }.shift() }, (SRCCOPY, &Pattern::Solid(0)))
}

/// 転送元の矩形 `from` の画素を、行の順に転送先の形式の生の値にする ([`blt::source_pixels`])。
pub(super) fn source_pixels(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, source: &Pixels, from: Area, to: (&Pixels, Mix, Placing)) -> Result<Vec<u32>, End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    blt::source_pixels(gdi, &mut sake::win::step::Guest::new(env, process), source, from, to).map_err(|halt| stopped(api, halt))
}

/// 転送元の DC と DIB。
pub(super) fn target_of_source(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    if handle == 0 {
        return Err(unsupported(api, Gdi32Case::RopWithSourceNullDc));
    }
    source_target(ctx, api, handle)
}
