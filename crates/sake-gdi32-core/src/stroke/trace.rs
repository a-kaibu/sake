//! 図形の輪郭をペンでなぞる。

use sake_num::{Absent, OrAbsent as _};
use sake_geom::FillRule;
use sake_raster::gdi::map::Tip;
use sake_raster::gdi::figure::{Figure, Spot};
use sake_raster::gdi::wide::Diameter;
use sake_raster::gdi::wide::{Nib, Uncut};
use sake_raster::gdi::{Rows, scan};
use sake_winapi::step::Halt;

use super::{Board, Mixing, PenDraw, broken, pen_draw, refused};
use crate::brushing::{Inside, fill_shape};
use crate::canvas::{Canvas, Target};
use crate::cases::Gdi32Case;
use crate::dash::Phase;
use crate::dc::Hgdi;
use crate::ink::{self, Stroke, Unmeasured, style_kind};
use crate::inside::{Centre, centre, frame_rows, inset};
use crate::line;
use crate::state::DcState;
use crate::surface::Area;
use crate::tools::Brush;

/// R2_COPYPEN の番号。
pub(super) const COPY_PEN: u32 = 13;

/// 輪郭をなぞるペン。
#[derive(Clone, Debug)]
pub struct Tracer {
    /// 色と線の種類。
    pub pen: PenDraw,
    /// 太いペンなら、その先。
    pub nib: Option<Nib>,
}

/// 図形の輪郭をなぞるペン。PS_NULL なら `None` (輪郭を引かない)。
///
/// # Errors
///
/// [`nib`] と [`pen_draw`] の誤り。
pub fn pen_frame(canvas: &mut dyn Canvas, dc: Hgdi, target: &Target) -> Result<Option<Tracer>, Halt> {
    let pen = pen_draw(canvas, dc, target)?;
    if pen.null() {
        return Ok(None);
    }
    let nib = nib(target, &pen)?;
    Ok(Some(Tracer { pen, nib }))
}

/// 箱が内へ寄る一番小さい直径: 1.5 画素 (1/16 画素で 24)。guest/insidepath.golden では 23 までは寄らず、27 からは寄る。
const INSET_FROM: u32 = 24;

/// 太い PS_INSIDEFRAME のペン `pen` の、装置の上の直径 (1/16 画素)。ほかのペンと細いペンは `None`。図形はこの半分だけ内の
/// 箱で引く (guest/insideell.golden・guest/insidepath.golden)。
///
/// # Errors
///
/// 丸める向きの分からない直径。
///
/// # 契約
/// - 後: 伸縮する写像の下でも、画素に丸める前の直径 @test(only_a_wide_inside_frame_pen_has_an_inside_diameter)
pub fn inside_diameter(pen: Option<&PenDraw>) -> Result<Option<Diameter>, Halt> {
    let Some(pen) = pen.filter(|pen| pen.frames_inside()) else { return Ok(None) };
    let spread = pen.spread.ok_or(refused(Gdi32Case::InsideFrameShape))?;
    // 縦横とも 1.5 画素に満たないペンでは、箱は寄らない。片方だけが満たないペンは測っていない。
    match (spread.across >= INSET_FROM, spread.down >= INSET_FROM) {
        (true, true) => Ok(Some(spread)),
        (false, false) => Ok(None),
        _ => Err(refused(Gdi32Case::InsideFrameShape)),
    }
}

/// 箱を持つ図形の輪郭をなぞるペン ([`pen_frame`])。太い PS_INSIDEFRAME は箱を縮めるので拒む。
///
/// # Errors
///
/// [`pen_frame`] の誤りと、太い PS_INSIDEFRAME。
pub fn shape_frame(canvas: &mut dyn Canvas, dc: Hgdi, target: &Target) -> Result<Option<Tracer>, Halt> {
    let frame = pen_frame(canvas, dc, target)?;
    if frame.as_ref().is_some_and(|frame| frame.nib.is_some() && style_kind(frame.pen.style) == 6) {
        return Err(refused(Gdi32Case::InsideFrameShape));
    }
    Ok(frame)
}

/// PS_NULL でないペン `pen` の先。細い化粧のペンなら `None`。
///
/// # Errors
///
/// 写像で伸びる太いペンと、[`geometric_nib`] の誤り。
pub fn nib(target: &Target, pen: &PenDraw) -> Result<Option<Nib>, Halt> {
    if pen.cosmetic() {
        return Ok(None);
    }
    if let Some(Tip::Oval(diameter)) = pen.tip {
        return Ok(Some(Nib::oval(diameter)));
    }
    if pen.tip.is_none() && target.dc.place().map().shift().is_none() {
        return Err(refused(Gdi32Case::MappedDrawing));
    }
    geometric_nib(&target.dc, Stroke { style: pen.style, width: pen.width, user: pen.user }).map(Some)
}

/// 線の形 `stroke` の太いペンの先 ([`ink::nib`])。継ぎの限りは DC のもの (SetMiterLimit)。
///
/// # Errors
///
/// 測っていない線の種類、キャップ、継ぎ。
pub fn geometric_nib(dc: &DcState, stroke: Stroke) -> Result<Nib, Halt> {
    ink::nib(stroke, dc.attributes.miter().value()).map_err(|why| {
        refused(match why {
            Unmeasured::LineStyle => Gdi32Case::UnmeasuredLineStyle,
            Unmeasured::Cap => Gdi32Case::UnmeasuredCap,
            Unmeasured::Join => Gdi32Case::UnmeasuredJoin,
        })
    })
}

/// 破線に切れない訳の、断りの名前。
#[must_use]
pub const fn uncut_case(why: Uncut) -> Gdi32Case {
    match why {
        Uncut::TooMany => Gdi32Case::TooManyDashes,
        Uncut::Undecided => Gdi32Case::UndecidedDash,
    }
}

/// 太いペン `nib` が輪郭 `figures` をなぞった跡の行ごとの区間。
fn trail(nib: &Nib, target: &Target, figures: &[Figure]) -> Result<Rows, Halt> {
    let traced: Result<Vec<Vec<Vec<Spot>>>, Uncut> = figures.iter().map(|figure| nib.trace(figure)).collect();
    let loops: Vec<Vec<Spot>> = traced.map_err(|why| refused(uncut_case(why)))?.into_iter().flatten().collect();
    Ok(scan::polygon_rows(&loops, FillRule::Winding, 0..i64::from(target.pixels.layout().height())))
}

impl Board<'_, '_> {
    /// 輪郭 `figures` を一つの描画としてなぞる。
    ///
    /// 太いペンなら全ての輪郭の跡を合わせた形をペンの色で一度だけ塗り、細いペンなら輪郭ごとに [`Board::stroke`]。
    ///
    /// # Errors
    ///
    /// 切れない破線、引けない範囲の線、読み書きできない帯。
    pub fn trace(&mut self, tracer: &Tracer, phase: Phase, figures: &[Figure]) -> Result<(), Halt> {
        if let Some(nib) = &tracer.nib {
            let trail = trail(nib, self.target, figures)?;
            return self.fill_rows(&trail, &Inside::pen(tracer.pen.color), Mixing::Alone);
        }
        // 描ける領域の外の画素は、数えるだけで並べない。
        let window = self.target.clip.bounds().absent(Absent::Empty, Area { left: 0, top: 0, right: 0, bottom: 0 });
        for figure in figures {
            self.stroke(&tracer.pen, phase, &line::path(&figure.outline(), window).ok_or(broken("線の範囲"))?)?;
        }
        Ok(())
    }

    /// 図形の中の行の区間 `inside` を選んだブラシで塗り、輪郭 `figures` を `tracer` でなぞる。
    ///
    /// 中空のブラシなら塗らない。太いペンで中も塗るときは、中は跡に入らない画素だけを塗り、R2_COPYPEN では曲線を折れ線にしてから
    /// なぞる。
    ///
    /// # Errors
    ///
    /// [`pattern`] と [`Board::trace`] の誤り。
    pub fn enclose(&mut self, tracer: Option<&Tracer>, phase: Phase, figures: &[Figure], inside: &Rows) -> Result<(), Halt> {
        let brush = self.brush()?;
        let Some(pat) = Inside::of(self.canvas, brush, self.target)? else {
            return match tracer {
                Some(tracer) => self.trace(tracer, phase, figures),
                None => Ok(()),
            };
        };
        let Some(tracer) = tracer else { return self.fill_rows(inside, &pat, Mixing::Alone) };
        if let Some(nib) = &tracer.nib {
            let trail = if self.target.dc.attributes.rop2() == COPY_PEN {
                trail(nib, self.target, &figures.iter().map(Figure::flattened).collect::<Vec<_>>())?
            } else {
                trail(nib, self.target, figures)?
            };
            self.fill_rows(&scan::outside(inside, &trail), &pat, Mixing::Together)?;
            return self.fill_rows(&trail, &Inside::pen(tracer.pen.color), Mixing::Together);
        }
        self.fill_rows(inside, &pat, Mixing::Alone)?;
        self.trace(tracer, phase, figures)
    }

    /// 太い PS_INSIDEFRAME の Rectangle を描く。形は [`crate::inside`]。
    ///
    /// # Errors
    ///
    /// 中心線の無い矩形、切れない破線、読み書きできない帯。
    pub fn insideframe_rectangle(&mut self, area: Area, pen: &PenDraw) -> Result<(), Halt> {
        let pen_width = i64::from(pen.width);
        let brush = self.brush()?;
        if !matches!(brush, Brush::Hollow) {
            fill_shape(self.canvas, self.guest, self.target, inset(area, pen_width), brush)?;
        }
        let height = i64::from(self.target.pixels.layout().height());
        let rows = match centre(area, pen_width).ok_or(broken("矩形の中心線"))? {
            Centre::Line(line, cap, join) => {
                let loops = Nib::new(pen.width, cap, join).trace(&line).map_err(|why| refused(uncut_case(why)))?;
                scan::polygon_rows(&loops, FillRule::Winding, 0..height)
            }
            Centre::Frame => frame_rows(area, pen_width, 0..height),
        };
        self.fill_rows(&rows, &Inside::pen(pen.color), Mixing::Alone)
    }
}
