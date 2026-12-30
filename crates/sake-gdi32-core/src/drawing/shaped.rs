//! 形を通す転送: `MaskBlt`・`PlgBlt` (guest/gdimask.golden・guest/gdiplg.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_geom::{Point, Size};
use sake_winapi::args::{Coord, Extent, Hbitmap, Hdc, RasterOp};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::dib::Blitting;
use super::transfer::{Placed, bitmap_of, input, nothing_to_stretch, refused, source_target};
use super::{device_point, draw_target};
use crate::blt::Masked;
use crate::blt::{self, Mix, Placing, Source, source_pixels};
use crate::cases::Gdi32Case;
use crate::clipping::drawn;
use crate::paint::Points;
use crate::parallelogram::{Parallelogram, Shape};
use crate::state::{Bitmap, Format};
use crate::stencil::Stencil;
use crate::surface::{Area, Depth, uses_pattern};

/// TRUE。
const TRUE: u32 = 1;
/// FALSE。
const FALSE: u32 = 0;

/// `MaskBlt`: マスクの画素ごとに 2 つの ROP のどちらかで写す。
///
/// 実機で測った規則 (guest/gdimask.golden):
/// - ROP4 の並び: 第 2 バイト (16–23 ビット) が前景、第 3 バイト (24–31 ビット) が背景の ROP3 の番号。
/// - マスクの白 (ビット 1) の画素は前景、他は背景の ROP で写す。位置は (mx+x, my+y) にずらす。マスクが NULL なら全ての画素が
///   前景 (guest/patshape.golden の others)。
/// - 幅か高さが 0 か負でも TRUE、DC が NULL なら FALSE、色のマスクなら FALSE。
///
/// # Errors
///
/// `BitBlt` の拒むもの、中空のブラシ、ビットマップでないマスク。
pub fn mask_blt(
    lent: Blitting<'_>,
    (dc, x, y, width, height, source_dc, sx, sy, mask, mx, my, rop): (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Hbitmap, Coord, Coord, RasterOp),
) -> Result<Answer, Halt> {
    if width.0 <= 0 || height.0 <= 0 {
        return Ok(Answer::new(TRUE));
    }
    if dc.0 == 0 {
        return Ok(Answer::new(FALSE));
    }
    let [_, _, fore, back] = rop.0.to_le_bytes();
    let input = input(lent.table, (dc, Placed { x, y, width, height }), (source_dc, sx, sy), uses_pattern(fore) || uses_pattern(back))?;
    let pattern = input.pattern.as_ref().ok_or_else(|| refused(Gdi32Case::RopWithHollowBrush))?;
    // マスク: 白黒の装置のビットマップならその画素、他は FALSE (実機と同じ)。
    let device = if mask.0 == 0 {
        None
    } else {
        match bitmap_of(lent.table, mask.0) {
            Some(Bitmap::Device(device)) if matches!(device.format, Format::Mono) => Some(device.clone()),
            Some(Bitmap::Device(_) | Bitmap::Dib(_) | Bitmap::Default | Bitmap::Artwork(_)) => return Ok(Answer::new(FALSE)),
            None => return Err(refused(Gdi32Case::MaskNotBitmap)),
        }
    };
    // マスクの位置は転送先の矩形の原点からのずれ。
    let origin = Point { x: input.area.left, y: input.area.top };
    let stencil = device.map(|mask| (Stencil { size: Size { width: mask.width, height: mask.height }, origin, start: Point { x: mx.0, y: my.0 } }, mask.pixels));
    let mut guest = Guest::new(&mut *lent.memory, lent.process);
    let from = Source { pixels: &input.source.pixels, mix: input.mix, shift: input.shift };
    Masked { mask: stencil, fore, back }.draw(lent.table, &mut guest, &input.target, input.area, from, pattern).map_err(drawn)?;
    Ok(Answer::new(TRUE))
}

/// 番地 `points` の論理の点を 3 つ読む。
fn corners(guest: &mut Guest<'_>, points: Va) -> Result<[(i32, i32); 3], Halt> {
    let mut read = |index: u32| -> Result<(i32, i32), Halt> {
        let at = Points(points.get()).at(index).ok_or(Halt::Broken(Broken::State("点の場所")))?;
        let [x, y] = guest.words::<2>(Va::new(at)).map_err(|_fault| refused(Gdi32Case::UnreadablePoint))?;
        Ok((x.cast_signed(), y.cast_signed()))
    };
    Ok([read(0)?, read(1)?, read(2)?])
}

/// `PlgBlt`: 転送元の矩形を平行四辺形に写す (guest/gdiplg.golden)。
///
/// 3 つの点と画素の対応は [`Parallelogram`]。DC が NULL なら FALSE、幅か高さが 0 か負でも TRUE。
///
/// # Errors
///
/// マスク、描けない DC、読めない点、32 ビットでない面、白黒と色の混ざった転送、転送元の外の画素。
pub fn plg_blt(
    lent: Blitting<'_>,
    (dc, points, source_dc, sx, sy, swidth, sheight, mask, _mx, _my): (Hdc, Va, Hdc, Coord, Coord, Extent, Extent, Hbitmap, Coord, Coord),
) -> Result<Answer, Halt> {
    if let Some(answer) = nothing_to_stretch(dc, swidth, sheight) {
        return Ok(answer);
    }
    if mask.0 != 0 {
        return Err(refused(Gdi32Case::MaskBlt));
    }
    // 3 つの点を読む: 上左・上右・下左。
    let target = draw_target(lent.table, dc)?;
    let mut guest = Guest::new(&mut *lent.memory, lent.process);
    let mut moved = [Point { x: 0, y: 0 }; 3];
    for (slot, (x, y)) in moved.iter_mut().zip(corners(&mut guest, points)?) {
        *slot = device_point(&target, x, y)?;
    }
    let source = source_target(lent.table, source_dc)?;
    if !matches!(source.pixels.layout().depth(), Depth::Rgb32) || !matches!(target.pixels.layout().depth(), Depth::Rgb32) {
        return Err(refused(Gdi32Case::SurfaceNot32));
    }
    let mix = blt::mix_of(lent.table, &source, &target)?;
    if mix != Mix::Same {
        return Err(refused(Gdi32Case::MixedMonoAndColorBlt));
    }
    // 転送元の矩形全体を読む。
    let size = Size { width: i64::from(swidth.0), height: i64::from(sheight.0) };
    let source_area = Area::at(Point { x: i64::from(sx.0), y: i64::from(sy.0) }, size);
    if source_area.intersect(source.pixels.layout().bounds()) != source_area {
        return Err(refused(Gdi32Case::BltOutsideSourceBitmap));
    }
    let pixels = source_pixels(lent.table, &mut guest, &source.pixels, source_area, (&target.pixels, mix, Placing::Copied)).map_err(drawn)?;
    let shape = match Parallelogram::shape(moved, size).ok_or(Halt::Broken(Broken::State("写像の係数")))? {
        Shape::Flat => return Ok(Answer::new(TRUE)),
        Shape::Spread(shape) => shape,
    };
    blt::parallelogram(lent.table, &mut guest, &target, &shape, &pixels).map_err(drawn)?;
    Ok(Answer::new(TRUE))
}
