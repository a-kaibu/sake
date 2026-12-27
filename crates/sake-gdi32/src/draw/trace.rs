//! 図形の輪郭をペンでなぞる: 細いペンは画素の線、太いペンは輪郭を太らせた輪の塗り。
use sake_gdi32_core::ink::{Unmeasured, style_kind};
use sake_gdi32_core::inside::{Centre, centre, frame_rows, inset};
use sake_gdi32_core::line;
use sake_raster::gdi::figure::{Figure, Spot};
use sake_raster::gdi::wide::{Nib, Uncut};

pub(crate) use sake_gdi32_core::ink::Stroke;

use super::shape::Mixing;
use super::*;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use crate::Gdi;
use crate::dash::Phase;

/// 輪郭をなぞるペン。
pub(super) struct Tracer {
    /// 色と線の種類。
    pub(super) pen: PenDraw,
    /// 太いペンなら、その先。
    pub(super) nib: Option<Nib>,
}

/// 図形の輪郭をなぞるペン。PS_NULL なら `None` (輪郭を引かない)。
///
/// # 契約
/// - 拒む: [`nib`] と [`pen_draw`] の拒むもの
/// - 後: 上の通り @test(sake::guests widendraw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ペンの描画の印を付けた後で止まる
pub(super) fn pen_frame(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas) -> Result<Option<Tracer>, End> {
    let pen = pen_draw(ctx, api, canvas)?;
    if pen.null() {
        return Ok(None);
    }
    let nib = nib(api, canvas.target(), &pen)?;
    Ok(Some(Tracer { pen, nib }))
}

/// 箱を持つ図形の輪郭をなぞるペン ([`pen_frame`])。太い PS_INSIDEFRAME は箱を縮めるので拒む。
pub(super) fn shape_frame(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas) -> Result<Option<Tracer>, End> {
    let frame = pen_frame(ctx, api, canvas)?;
    if frame.as_ref().is_some_and(|frame| frame.nib.is_some() && style_kind(frame.pen.style) == 6) {
        return Err(unsupported(api, Gdi32Case::InsideFrameShape));
    }
    Ok(frame)
}

/// ペン `pen` の先。細い化粧のペンなら `None`。
///
/// # 契約
/// - 前: `pen` は PS_NULL でない
/// - 拒む: ExtCreatePen の破線の太いペン、知らないキャップか継ぎ、写像で伸びる太いペンは `Unsupported`
/// - 後: 継ぎの限りは DC のもの (SetMiterLimit) @test(sake::guests widendraw::the_default_host_matches_windows)
pub(super) fn nib(api: &'static str, target: &Target, pen: &PenDraw) -> Result<Option<Nib>, End> {
    if pen.cosmetic() {
        return Ok(None);
    }
    if target.dc.place().map().shift().is_none() {
        return Err(unsupported(api, Gdi32Case::MappedDrawing));
    }
    geometric_nib(api, &target.dc, Stroke { style: pen.style, width: pen.width, user: pen.user }).map(Some)
}

/// 線の形 `stroke` の太いペンの先 ([`sake_gdi32_core::ink::nib`])。
///
/// # 契約
/// - 拒む: 測っていない線の種類、キャップ、継ぎは `Unsupported`
pub(crate) fn geometric_nib(api: &'static str, dc: &DcState, stroke: Stroke) -> Result<Nib, End> {
    sake_gdi32_core::ink::nib(stroke, dc.attributes.miter().value()).map_err(|why| {
        unsupported(api, match why {
            Unmeasured::LineStyle => Gdi32Case::UnmeasuredLineStyle,
            Unmeasured::Cap => Gdi32Case::UnmeasuredCap,
            Unmeasured::Join => Gdi32Case::UnmeasuredJoin,
        })
    })
}

/// 輪郭 `figures` を一つの描画としてなぞる。
///
/// # 契約
/// - 拒む: [`stroke`] の拒むもの
/// - 後: 太いペンなら、全ての輪郭の跡を合わせた形をペンの色で一度だけ塗る。細いペンなら輪郭ごとに [`stroke`] @test(sake::guests widendraw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の画素を書いた後で止まる
pub(super) fn trace(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, tracer: &Tracer, phase: Phase, figures: &[Figure]) -> Result<(), End> {
    if let Some(nib) = &tracer.nib {
        let target = canvas.target();
        return fill_fixed_rows_pattern(ctx, target, &trail(api, nib, target, figures)?, &Pattern::Solid(tracer.pen.color), Mixing::Alone);
    }
    for figure in figures {
        stroke(ctx, api, canvas, &tracer.pen, phase, &line::path(&figure.outline()).ok_or(state("線の範囲"))?)?;
    }
    Ok(())
}

/// 破線に切れない訳の、断りの名前。
pub(crate) const fn uncut_case(why: Uncut) -> Gdi32Case {
    match why {
        Uncut::TooMany => Gdi32Case::TooManyDashes,
        Uncut::Undecided => Gdi32Case::UndecidedDash,
    }
}

/// 太いペン `nib` が輪郭 `figures` をなぞった跡の行ごとの区間。
fn trail(api: &'static str, nib: &Nib, target: &Target, figures: &[Figure]) -> Result<Rows, End> {
    let traced: Result<Vec<Vec<Vec<Spot>>>, Uncut> = figures.iter().map(|figure| nib.trace(figure)).collect();
    let traced = match traced {
        Ok(traced) => traced,
        Err(why) => return Err(unsupported(api, uncut_case(why))),
    };
    let loops: Vec<Vec<Spot>> = traced.into_iter().flatten().collect();
    Ok(scan::polygon_rows(&loops, true, 0..i64::from(target.pixels.layout().height())))
}

/// 図形の中の行の区間 `inside` を選んだブラシで塗り、輪郭 `figures` を `tracer` でなぞる。
///
/// # 契約
/// - 拒む: [`pattern`] と [`trace`] の拒むもの
/// - 後: 中空のブラシなら塗らない。太いペンで中も塗るときは、曲線を折れ線にしてからなぞり、中は跡に入らない画素だけを塗る @test(sake::guests widendraw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の画素を書いた後で止まる
pub(super) fn enclose(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, tracer: Option<&Tracer>, phase: Phase, figures: &[Figure], inside: &Rows) -> Result<(), End> {
    let target = canvas.target();
    let brush = selected_brush(ctx, &target.dc)?;
    let fill = pattern(ctx.dll(), brush, target).map_err(|halt| stopped(api, halt))?;
    let Some(pat) = fill else {
        return match tracer {
            Some(tracer) => trace(ctx, api, canvas, tracer, phase, figures),
            None => Ok(()),
        };
    };
    let Some(tracer) = tracer else { return fill_fixed_rows_pattern(ctx, target, inside, &pat, Mixing::Alone) };
    if let Some(nib) = &tracer.nib {
        let trail = if target.dc.attributes.rop2() == 13 { trail(api, nib, target, &figures.iter().map(Figure::flattened).collect::<Vec<_>>())? } else { trail(api, nib, target, figures)? };
        fill_fixed_rows_pattern(ctx, target, &scan::outside(inside, &trail), &pat, Mixing::Together)?;
        return fill_fixed_rows_pattern(ctx, target, &trail, &Pattern::Solid(tracer.pen.color), Mixing::Together);
    }
    fill_fixed_rows_pattern(ctx, target, inside, &pat, Mixing::Alone)?;
    trace(ctx, api, canvas, tracer, phase, figures)
}

/// 太い PS_INSIDEFRAME の Rectangle を描く。
///
/// 形は [`sake_gdi32_core::inside`]。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, &PenDraw) -> Result<(), End>)]
pub(super) fn draw_insideframe_rectangle(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, pen: &PenDraw) -> Result<(), End> {
    let pen_width = i64::from(pen.width);
    let brush = selected_brush(ctx, &target.dc)?;
    if !matches!(brush, Brush::Hollow) {
        fill_shape(ctx, api, target, inset(area, pen_width), brush)?;
    }
    let height = i64::from(target.pixels.layout().height());
    let rows = match centre(area, pen_width).ok_or(state("矩形の中心線"))? {
        Centre::Line(line, cap, join) => {
            let loops = match Nib::new(pen.width, cap, join).trace(&line) {
                Ok(loops) => loops,
                Err(why) => return Err(unsupported(api, uncut_case(why))),
            };
            scan::polygon_rows(&loops, true, 0..height)
        }
        Centre::Frame => frame_rows(area, pen_width, 0..height),
    };
    fill_fixed_rows_pattern(ctx, target, &rows, &Pattern::Solid(pen.color), Mixing::Alone)
}
