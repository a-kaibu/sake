//! 走査で得た行の区間を模様で塗ること。

use sake_raster::gdi::figure::Figure;
use sake_raster::gdi::{Rows, scan};
use sake_raster::geom::Point;
use sake_winapi::step::Halt;

use super::{Board, broken};
use crate::brushing::{Inside, paint};
use crate::canvas::Target;
use crate::ink::{Inked, rop2};
use crate::surface::{Area, Depth};
use crate::tile::Reading;

/// 走査で塗る画素に、混ぜ方 (SetROP2) をどう当てるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mixing {
    /// ブラシかペンの一方だけで塗る。[`halved`] の規則が当たる。
    Alone,
    /// 太いペンとブラシを一つの描画で塗る。どの画素も [`rop2`] の値になる
    /// (widenblend プローブの 16 ビットの面で実測)。
    Together,
}

/// 領域やパスの走査で塗る、偶数か奇数の列 `x` の画素の値。16 ビットの面で R2_NOTCOPYPEN だけ、GDI は 2 画素の
/// 上位側の色を 0 として混ぜるので、偶数 x ではブラシの反転、奇数 x では白になる
/// (kikizake lines の random-34 と rop4 probe で実測)。Rectangle の中の塗りには無い規則。
#[must_use]
pub const fn halved(target: &Target, x: u32, ink: Inked) -> u32 {
    let mode = target.dc.attributes.rop2();
    if mode == 4 && matches!(target.pixels.layout().depth(), Depth::Rgb555 | Depth::Rgb565) {
        return if x & 1 == 0 { !ink.pen } else { !0 };
    }
    rop2(mode, ink)
}

/// 輪郭 `figure` で囲んだ中の、DC の塗り方の行ごとの区間。
#[must_use]
pub fn inside_rows(target: &Target, figure: &Figure) -> Rows {
    scan::polygon_rows(&[figure.outline()], target.dc.attributes.polyfill() == 2, 0..i64::from(target.pixels.layout().height()))
}

impl Board<'_, '_> {
    /// 28.4 の走査で得た行の区間を、用意済みの模様で塗る。
    ///
    /// # Errors
    ///
    /// 座標の溢れと、[`Board::fill_scanned`] の誤り。
    pub fn fill_rows(&mut self, rows: &[(i64, Vec<(i64, i64)>)], pat: &Inside, mixing: Mixing) -> Result<(), Halt> {
        for (y, spans) in rows {
            for (left, right) in spans {
                let area = Area { left: *left, top: *y, right: *right, bottom: y.checked_add(1).ok_or(broken("図形の行"))? };
                self.fill_scanned(area, pat, mixing)?;
            }
        }
        Ok(())
    }

    /// 図形の走査で得た矩形を、clip の中だけ模様で塗る。
    ///
    /// # Errors
    ///
    /// 作れない模様と、読み書きできない帯。
    pub fn fill_scanned(&mut self, area: Area, pat: &Inside, mixing: Mixing) -> Result<(), Halt> {
        let target = self.target;
        let mode = target.dc.attributes.rop2();
        for &part in target.clip.intersect(area).areas() {
            let pat = pat.laid(part, Reading::of_rop2(mode))?;
            let pixel = |x, y, old| {
                let Some(pen) = pat.value(Point { x, y }) else { return Ok(old) };
                let value = Inked { pen, below: old };
                Ok::<_, Halt>(match mixing {
                    Mixing::Alone => halved(target, x, value),
                    Mixing::Together => rop2(mode, value),
                })
            };
            paint(self.canvas, self.guest, &target.pixels, part, pixel, |halt| halt)?;
        }
        Ok(())
    }
}
