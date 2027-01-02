//! 形のある転送: マスクで 2 つの ROP を選ぶ MaskBlt と、平行四辺形に写す PlgBlt。

use sake_geom::Point;
use sake_raster::color::Rgb;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{Source, broken, read_parts};
use crate::brushing::{Pattern, paint};
use crate::canvas::{Canvas, Target};
use crate::mono::WHITE;
use crate::parallelogram::{Parallelogram, Pick};
use crate::stencil::Stencil;
use crate::surface::{Area, Operands, rop3};
use crate::tile::Reading;

/// マスクの白い画素は `fore`、他の画素は `back` の ROP3 の番号で写す転送。
pub struct Masked {
    /// マスクの置き方と画素 (上の行から)。無ければ全ての画素が前景。
    pub mask: Option<(Stencil, Vec<Rgb>)>,
    /// 前景の ROP3 の番号。
    pub fore: u8,
    /// 背景の ROP3 の番号。
    pub back: u8,
}

impl Masked {
    /// 転送元の画素を、転送先の clip と `area` の重なる矩形へ写す。転送の矩形の並びごとに、転送元を全部読んでから書く。
    ///
    /// # Errors
    ///
    /// [`read_parts`] の誤りと、読み書きできない帯。
    pub fn draw(&self, canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, area: Area, source: Source<'_>, pat: &Pattern) -> Result<(), Halt> {
        for (part, pixels) in read_parts(canvas, guest, target, area, source, &mut Vec::new())? {
            let mut next = pixels.into_iter();
            // マスクが無ければ、前景の ROP だけの転送と同じ読み方。
            let pat = pat.laid(part, if self.mask.is_some() { Reading::Mixed } else { Reading::of_rop3(self.fore) })?;
            let pixel = |x, y, old| {
                let source = next.next().ok_or(broken("転送元の画素の数"))?;
                // マスクの画素: 白なら前景、他は背景。面の外は背景とみなす。
                let foreground = self.mask.as_ref().is_none_or(|(stencil, pixels)| {
                    stencil.index(Point { x: i64::from(x), y: i64::from(y) }).is_some_and(|index| pixels.get(index) == Some(&WHITE))
                });
                let code = if foreground { self.fore } else { self.back };
                Ok::<_, Halt>(rop3(code, Operands { pattern: pat.at(sake_raster::geom::Point { x, y }), source, destination: old }))
            };
            paint(canvas, guest, &target.pixels, part, pixel, |halt| halt)?;
        }
        Ok(())
    }
}

/// 平行四辺形 `shape` の中の画素を、対応する転送元の画素 `pixels` (転送元の矩形を上の行から) にする。
///
/// # Errors
///
/// 走査の矩形や分子があふれる形、足りない転送元の画素、読み書きできない帯。
pub fn parallelogram(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, shape: &Parallelogram, pixels: &[u32]) -> Result<(), Halt> {
    for part in target.clip.intersect(shape.bounds().ok_or(broken("走査の矩形"))?).areas() {
        let pixel = |x, y, old| match shape.pick(Point { x: i64::from(x), y: i64::from(y) }).ok_or(broken("写像の分子"))? {
            Pick::Outside => Ok::<_, Halt>(old),
            Pick::Source(index) => pixels.get(index).copied().ok_or(broken("転送元の画素")),
        };
        paint(canvas, guest, &target.pixels, *part, pixel, |halt| halt)?;
    }
    Ok(())
}
