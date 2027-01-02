//! ペンの色と線の種類と、画素の線 (ROP2 と破線)。

use sake_num::Clamped as _;
use sake_raster::gdi::wide::Diameter;
use sake_raster::gdi::map::{Mapping, Tip};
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
use crate::extpen::PS_GEOMETRIC;
use crate::ink::{Inked, rop2, style_kind};
use crate::line::Drawn;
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
    /// 写像の整数倍の拡大で `width` を装置の太さにしたペンか。図形も点を写すだけで描ける。
    pub magnified: bool,
    /// 伸縮する写像で形の決まったペンの先。`width` は丸い先なら装置の太さ、楕円の先なら論理の太さ。
    pub tip: Option<Tip>,
    /// 装置の上の直径 (1/16 画素)。先を画素に丸める前の大きさ。丸める向きの分からない直径と、ペンの無い DC は `None`。
    pub spread: Option<Diameter>,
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
        self.tip.is_none() && self.width <= 1 && self.style & 0x0001_0000 == 0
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
    let Some(pen) = canvas.pen_on(&target.dc) else { return Ok(PenDraw::ABSENT) };
    let color = raw(canvas, target, pen.color)?;
    let shape = PenDraw::shaped(target.dc.place().map(), Pen { style: pen.style, width: pen.width, ext: pen.ext }, pen.user);
    Ok(PenDraw { color, ..shape })
}

impl PenDraw {
    /// ペンの無い DC の、色 0 の実線。
    pub const ABSENT: PenDraw = PenDraw { color: 0, style: 0, width: 0, ext: false, user: UserRuns::NONE, magnified: false, tip: None, spread: None };

    /// 写像 `map` の下でペン `pen` を引くときの形。色は 0。
    ///
    /// # 契約
    /// - 後: 平行移動だけの写像では論理の太さがそのまま装置の太さ @test(an_unstretched_pen_keeps_its_width)
    #[must_use]
    pub fn shaped(map: &Mapping, pen: Pen, user: UserRuns) -> PenDraw {
        let tip = line_tip(map, pen);
        // 装置の太さが 1 画素になる CreatePen の実線のペンは、太らせた形でなく画素の線を引く (guest/scaledraw.golden)。
        if !pen.ext && tip == Some(Tip::Width(1)) && matches!(style_kind(pen.style), 0 | 6) {
            return PenDraw { color: 0, style: pen.style, width: 1, ext: false, user, magnified: false, tip: None, spread: Some(round(1)) };
        }
        let width = match tip {
            Some(Tip::Width(pixels)) => pixels,
            Some(Tip::Oval(_)) | None => pen.width,
        };
        // 先の形を測っていない太さでも、伸縮した直径は写像で決まる (guest/insidepath.golden の 103/16 画素)。
        let spread = match map.shift() {
            None => map.pen_diameter(pen.width),
            Some(_) => Some(round(pen.width)),
        };
        PenDraw { color: 0, style: pen.style, width, ext: pen.ext, user, magnified: tip.is_some() && map.magnification().is_some(), tip, spread }
    }

    /// 図形の箱を内へ寄せて引く太い PS_INSIDEFRAME のペンか。
    #[must_use]
    pub const fn frames_inside(&self) -> bool {
        !self.cosmetic() && style_kind(self.style) == 6
    }
}

/// 太さ `pixels` の丸いペンの直径 (1/16 画素)。
const fn round(pixels: u32) -> Diameter {
    Diameter { across: pixels.saturating_mul(16), down: pixels.saturating_mul(16) }
}

/// ペンの線の種類、論理の太さ、ExtCreatePen で作ったかどうか。
#[derive(Clone, Copy)]
pub struct Pen {
    /// 線の種類。
    pub style: u32,
    /// 論理の太さ。
    pub width: u32,
    /// ExtCreatePen で作ったか。
    pub ext: bool,
}

/// 線を引くときのペン `pen` の装置の先。太さ 1 の CreatePen は、横を 3/2 倍以上に伸ばさない写像では縦の伸びに依らず画素の線
/// (kikizake の xform の記録)。WidenPath はこの場合も装置の先 ([`mapped_tip`]) で太らせる (guest/scaledraw.golden)。
///
/// # 契約
/// - 後: 横を伸ばさない写像の太さ 1 の CreatePen は `None`、他は [`mapped_tip`] @test(a_one_wide_pen_stays_cosmetic_unless_stretched_across)
#[must_use]
pub fn line_tip(map: &Mapping, pen: Pen) -> Option<Tip> {
    let thin = !pen.ext && pen.width == 1 && !map.stretches_across();
    mapped_tip(map, pen).filter(|_| !thin)
}

/// 伸縮する写像の下の太いペン `pen` の装置の先。平行移動だけの写像と、測っていないペンや写像なら `None`。
///
/// CreatePen は太さ 1 以上、ExtCreatePen は丸い端と継ぎの実線の幾何のペンで太さ 1 以上
/// (guest/penmap.golden・scalepen.golden・scaledraw.golden)。
#[must_use]
pub fn mapped_tip(map: &Mapping, Pen { style, width, ext }: Pen) -> Option<Tip> {
    if map.shift().is_some() {
        return None;
    }
    let measured = if ext {
        style & PS_GEOMETRIC != 0 && matches!(style_kind(style), 0 | 6) && style & 0xFF00 == 0 && width >= 1
    } else {
        width >= 1
    };
    if measured { map.pen_tip(width) } else { None }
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

    /// 一つの描画の画素 `drawn` (引く順に数えたもののうち描ける領域のもの) を、ペンの線の種類で書く。終点は含まない (実機で測った規則)。
    ///
    /// 灯る画素はペンの色、消える画素は背景が OPAQUE で CreatePen のペンのときだけ背景の色。DC の破線の位相は `phase` に
    /// 従って画素の数だけ進む。PS_NULL なら何も書かない。
    ///
    /// # Errors
    ///
    /// 無い DC、決められない背景の色、読み書きできない帯。
    pub fn stroke(&mut self, pen: &PenDraw, phase: Phase, drawn: &Drawn) -> Result<(), Halt> {
        let start = self.canvas.state_mut(self.dc).ok_or(broken("DC が無い"))?.pen.advance(phase, u32::clamped(drawn.count));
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
        for &(index, spot) in &drawn.seen {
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
