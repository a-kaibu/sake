//! 画像を描く位置と、描く行。

use sake_gl::framebuffer;
use super::*;

/// 画像を描く所。
pub(super) struct Spot {
    /// ラスタの位置の、窓の座標。
    pub(super) window: [f64; 3],
    /// ラスタの位置の、単精度の窓の座標と切り取りの w。
    pub(super) shown: [f32; 4],
    /// 画素の拡大。
    pub(super) zoom: [f32; 2],
    /// 面の書ける範囲。
    pub(super) bounds: Bounds,
}

/// 今の文脈の、画像を描く所。
///
/// # 契約
/// - 拒む: 今の文脈が無いか、ラスタの位置が使えなければ `None`
/// - 後: 今の状態の値 @test(sake::guests gldib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>) -> Option<Spot>)]
pub(super) fn brushed(ctx: &mut Ctx<'_, '_, Opengl32>) -> Option<Spot> {
    let thread = ctx.thread();
    fitted(ctx)?;
    let Stage { context, shared, frame } = ctx.dll_mut().driver.stage(thread)?;
    let offscreen = framebuffer::blank(context, shared);
    let frame = offscreen.as_ref().absent(Absent::Unset, frame);
    let raster = context.groups.current.raster;
    let (_, height) = frame.size();
    raster.valid.then(|| Spot { window: raster.window(height), shown: raster.shown(height), zoom: context.groups.transfer.zoom, bounds: writable(frame, &context.groups) })
}

/// 読んだ行: 行の番号、バイト、初めの画素のビット。
type Row = (u32, Vec<u8>, u8);

/// 画像 `image` の、置き方 `stamp` で描く所のある行と、その行の画素の続きのバイト。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 下の行からの行。触れられなければ、その前の画素までと、access violation の答え @test(sake::guests glfault::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &Image, &Stamp, &Pixels) -> Result<(Vec<(u32, Vec<u8>, u8)>, Option<Reply>), End>)]
pub(super) fn image_rows(ctx: &mut Ctx<'_, '_, Opengl32>, image: &Image, stamp: &Stamp, from: &Pixels<'_>) -> Result<(Vec<Row>, Option<Reply>), End> {
    let (store, columns) = (from.store(), stamp.across.reach(image.width));
    let mut rows = Vec::new();
    if columns.is_empty() {
        return Ok((rows, None));
    }
    for row in stamp.up.reach(image.height).filter(|row| !stamp.up.cells(*row).is_empty()) {
        let piece = image.piece(&store, row, Span { start: columns.start, len: span_length(&columns) });
        let (bytes, reply) = bytes_of(ctx, from, &piece, image.unit(true))?;
        rows.push((row, bytes, piece.bit));
        if reply.is_some() {
            return Ok((rows, reply));
        }
    }
    Ok((rows, None))
}
