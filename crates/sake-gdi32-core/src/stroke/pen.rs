//! ペンの色と線の種類と、画素の線 (ROP2 と破線)。

use sake_num::Clamped as _;
use sake_raster::gdi::styled::UserRuns;
use sake_winapi::step::Halt;

use super::trace::COPY_PEN;
use super::{Board, broken, refused};
use crate::brushing::{self, paint, solid_raw};
use crate::canvas::{Canvas, Target};
use crate::cases::Gdi32Case;
use crate::colorref::ColorRef;
use crate::dash::{Phase, dash_pattern, lit_after};
use crate::dc::{Hgdi, OPAQUE};
use crate::ink::{Inked, rop2, style_kind};
use crate::surface::Area;

/// 線を引くペン: 転送先の形式の色と線の種類。
#[derive(Clone, Copy, Debug)]
pub struct PenDraw {
    /// 転送先の画素の値の色。
    pub color: u32,
    /// 線の種類 (CreatePen なら 0 から 6、ExtCreatePen ならキャップ・ジョイン・幾何の印も)。
    pub style: u32,
    /// 太さ (0 は 1 画素と同じ)。
    pub width: u32,
    /// ExtCreatePen で作ったペンなら真 (消灯の画素に背景を塗らない)。
    pub ext: bool,
    /// PS_USERSTYLE の長さの並び。
    pub user: UserRuns,
    /// 写像の拡大で `width` を装置の太さにしたペンか。点を写すだけで描ける。
    pub magnified: bool,
}

impl PenDraw {
    /// 何も引かないペン (PS_NULL) か。
    #[must_use]
    pub const fn null(&self) -> bool {
        style_kind(self.style) == 5
    }

    /// 太さが写像で変わらず、画素の線を引く化粧のペンか。
    #[must_use]
    pub const fn cosmetic(&self) -> bool {
        self.width <= 1 && self.style & 0x0001_0000 == 0
    }

    /// 画素の線を引く実線か。太さ 1 の幾何のペンは形を塗るので入らない。
    #[must_use]
    pub const fn thin_solid(&self) -> bool {
        self.cosmetic() && style_kind(self.style) == 0
    }
}

/// DC `dc` のペンを描画に使い、色を描く先 `target` の形式にして、線の種類とともに返す。ペンが無ければ色 0 の実線。
///
/// # Errors
///
/// 無い DC、[`brushing::ink`] の拒む色、色表の無い DIB。
pub fn pen_draw(canvas: &mut dyn Canvas, dc: Hgdi, target: &Target) -> Result<PenDraw, Halt> {
    canvas.state_mut(dc).ok_or(broken("DC が無い"))?.pen.apply();
    let Some(pen) = canvas.pen_on(&target.dc) else {
        return Ok(PenDraw { color: 0, style: 0, width: 0, ext: false, user: UserRuns::NONE, magnified: false });
    };
    let color = raw(canvas, target, pen.color)?;
    // CreatePen の太さのあるペンは、整数倍の拡大の下では装置の太さのペン。
    let times = target.dc.place().map().magnification().filter(|_| !pen.ext && pen.width > 0);
    let width = match times {
        Some(times) => pen.width.checked_mul(times.get()).ok_or(refused(Gdi32Case::MappedDrawing))?,
        None => pen.width,
    };
    Ok(PenDraw { color, style: pen.style, width, ext: pen.ext, user: pen.user, magnified: times.is_some() })
}

/// COLORREF の、描く先の画素の値。
fn raw(canvas: &dyn Canvas, target: &Target, color: ColorRef) -> Result<u32, Halt> {
    let color = brushing::ink(canvas, target, color)?;
    solid_raw(color, target.pixels.layout().depth(), target.pixels.palette()).ok_or(refused(Gdi32Case::DibEmptyColorTable))
}

impl Board<'_, '_> {
    /// 装置の座標 `(x, y)` の 1 画素を色 `color` と DC の ROP2 で書く。clip の外なら何もしない。
    ///
    /// # Errors
    ///
    /// 座標の溢れと、読み書きできない帯。
    pub(super) fn paint_pixel(&mut self, (x, y): (i64, i64), color: u32) -> Result<(), Halt> {
        let area = Area { left: x, top: y, right: x.checked_add(1).ok_or(broken("図形の画素"))?, bottom: y.checked_add(1).ok_or(broken("図形の画素"))? };
        let mode = self.target.dc.attributes.rop2();
        for part in self.target.clip.intersect(area).areas() {
            paint(self.canvas, self.guest, &self.target.pixels, *part, |_, _, old| Ok::<_, Halt>(rop2(mode, Inked { pen: color, below: old })), |halt| halt)?;
        }
        Ok(())
    }

    /// 一つの描画の全ての画素 `spots` (引く順、面の外も含む) を、ペンの線の種類で書く。終点は含まない (実機で測った規則)。
    ///
    /// 灯る画素はペンの色、消える画素は背景が OPAQUE で CreatePen のペンのときだけ背景の色。DC の破線の位相は `phase` に
    /// 従って画素の数だけ進む。PS_NULL なら何も書かない。
    ///
    /// # Errors
    ///
    /// 無い DC、決められない背景の色、読み書きできない帯。
    pub fn stroke(&mut self, pen: &PenDraw, phase: Phase, spots: &[(i64, i64)]) -> Result<(), Halt> {
        let start = self.canvas.state_mut(self.dc).ok_or(broken("DC が無い"))?.pen.advance(phase, u32::clamped(spots.len()));
        if pen.null() {
            return Ok(());
        }
        let pattern = dash_pattern(style_kind(pen.style), &pen.user);
        // ExtCreatePen で作ったペンは消灯の画素に背景を塗らない (kikizake lines-32 の dash-extpen-opaque)。
        let gap = if !pattern.is_empty() && !pen.ext && self.target.dc.attributes.mode() == OPAQUE {
            Some(raw(self.canvas, self.target, self.target.dc.attributes.background())?)
        } else {
            None
        };
        for (index, &spot) in spots.iter().enumerate() {
            let color = if lit_after(&pattern, start, index) {
                if !pattern.is_empty() {
                    self.lit.insert(spot);
                }
                Some(pen.color)
            } else if self.lit.contains(&spot) && self.target.dc.attributes.rop2() == COPY_PEN {
                None
            } else {
                gap
            };
            if let Some(color) = color {
                self.paint_pixel(spot, color)?;
            }
        }
        Ok(())
    }
}
