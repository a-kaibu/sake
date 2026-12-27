//! 図形の輪郭をペンでなぞる: 細いペンは画素の線、太いペンは輪郭を太らせた輪の塗り。
use std::ops::Range;

use sake_raster::gdi::figure::{Figure, Segment, Spot};
use sake_raster::gdi::styled::UserRuns;
use sake_raster::gdi::wide::{Broken, Cap, Join, Nib, Uncut};

use super::shape::Mixing;
use super::*;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use crate::Gdi;
use crate::dash::Phase;
use crate::pen::PS_GEOMETRIC;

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
/// - 変える: ctx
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
    if frame.as_ref().is_some_and(|frame| frame.nib.is_some() && frame.pen.style & 0xF == 6) {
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

/// 太いペンの線の形: 線の種類、太さ、利用者の模様。
#[derive(Clone, Copy)]
pub(crate) struct Stroke {
    /// 線の種類 (キャップ・ジョイン・幾何の印も)。
    pub(crate) style: u32,
    /// 太さ (0 は 1 画素と同じ)。
    pub(crate) width: u32,
    /// PS_USERSTYLE の長さの並び。
    pub(crate) user: UserRuns,
}

/// 線の形 `stroke` の太いペンの先。CreatePen の太いペンは、破線の種類でも実線になる。
pub(crate) fn geometric_nib(api: &'static str, dc: &DcState, stroke: Stroke) -> Result<Nib, End> {
    let Stroke { style, width, user } = stroke;
    let broken = if style & PS_GEOMETRIC == 0 {
        None
    } else {
        match style & 0xF {
            0 | 6 => None,
            1 => Some(Broken::Dash),
            2 => Some(Broken::Dot),
            3 => Some(Broken::DashDot),
            4 => Some(Broken::DashDotDot),
            7 => Some(Broken::User(user)),
            _ => return Err(unsupported(api, Gdi32Case::UnmeasuredLineStyle)),
        }
    };
    let cap = match style >> 8 & 3 {
        0 => Cap::Round,
        1 => Cap::Square,
        2 => Cap::Flat,
        _ => return Err(unsupported(api, Gdi32Case::UnmeasuredCap)),
    };
    let join = match style >> 12 & 3 {
        0 => Join::Round,
        1 => Join::Bevel,
        2 => Join::Miter(dc.attributes.miter.value()),
        _ => return Err(unsupported(api, Gdi32Case::UnmeasuredJoin)),
    };
    let solid = Nib::new(width, cap, join);
    Ok(match broken {
        Some(broken) => solid.broken(broken),
        None => solid,
    })
}

/// 輪郭 `figures` を一つの描画としてなぞる。
///
/// # 契約
/// - 拒む: [`stroke`] の拒むもの
/// - 後: 太いペンなら、全ての輪郭の跡を合わせた形をペンの色で一度だけ塗る。細いペンなら輪郭ごとに [`stroke`] @test(sake::guests widendraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の画素を書いた後で止まる
pub(super) fn trace(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, tracer: &Tracer, phase: Phase, figures: &[Figure]) -> Result<(), End> {
    if let Some(nib) = &tracer.nib {
        let target = canvas.target();
        return fill_fixed_rows_pattern(ctx, target, &trail(api, nib, target, figures)?, &Pattern::Solid(tracer.pen.color), Mixing::Alone);
    }
    for figure in figures {
        stroke(ctx, api, canvas, &tracer.pen, phase, &path_spots(&figure.outline())?)?;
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の画素を書いた後で止まる
pub(super) fn enclose(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, tracer: Option<&Tracer>, phase: Phase, figures: &[Figure], inside: &Rows) -> Result<(), End> {
    let target = canvas.target();
    let brush = selected_brush(ctx, &target.dc)?;
    let fill = pattern(ctx.dll(), api, brush, target)?;
    let Some(pat) = fill else {
        return match tracer {
            Some(tracer) => trace(ctx, api, canvas, tracer, phase, figures),
            None => Ok(()),
        };
    };
    let Some(tracer) = tracer else { return fill_fixed_rows_pattern(ctx, target, inside, &pat, Mixing::Alone) };
    if let Some(nib) = &tracer.nib {
        let trail = if target.dc.attributes.rop2 == 13 { trail(api, nib, target, &figures.iter().map(Figure::flattened).collect::<Vec<_>>())? } else { trail(api, nib, target, figures)? };
        fill_fixed_rows_pattern(ctx, target, &scan::outside(inside, &trail), &pat, Mixing::Together)?;
        return fill_fixed_rows_pattern(ctx, target, &trail, &Pattern::Solid(tracer.pen.color), Mixing::Together);
    }
    fill_fixed_rows_pattern(ctx, target, inside, &pat, Mixing::Alone)?;
    trace(ctx, api, canvas, tracer, phase, figures)
}

/// 太い PS_INSIDEFRAME の矩形の枠の行ごとの区間。
///
/// 実機の規則 (insidesweep プローブ): 中心線の両方向の長さが残る限り、枠は外側の矩形へ
/// ちょうどペンの太さだけ入った直角の帯になる。帯同士が重なる小さい矩形では全面を塗る。
fn inside_frame_rows(Area { left: l, top: t, right: r, bottom: b }: Area, pen_width: i64, rows: Range<i64>) -> Vec<(i64, Vec<(i64, i64)>)> {
    let height = b.saturating_sub(t);
    let mut found = Vec::new();
    for y in t.max(rows.start)..b.min(rows.end) {
        let row = y.saturating_sub(t);
        let mut spans = Vec::new();
        if row < pen_width || row >= height.saturating_sub(pen_width) {
            spans.push((l, r));
        } else {
            let left_end = l.saturating_add(pen_width).min(r);
            let right_start = r.saturating_sub(pen_width).max(l);
            if left_end >= right_start {
                spans.push((l, r));
            } else {
                spans.push((l, left_end));
                spans.push((right_start, r));
            }
        }
        found.push((y, spans));
    }
    found
}

/// 太い PS_INSIDEFRAME の Rectangle を描く。
///
/// 実機の規則 (insidesweep プローブ 864 通り): 中はペンの太さだけ入った矩形。枠は通常、
/// 外側の矩形へ太さだけ入った直角の帯。幅か高さがちょうどペンの太さで中心線が潰れるときは、
/// 残った方向へ平らな端の太い線になる。両方向とも潰れるときは、中心に置いた丸いペンの点になる。
/// 中心線の座標は半幅をそのまま引くので、奇数の太さでは半画素の座標になる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, &PenDraw) -> Result<(), End>)]
pub(super) fn draw_insideframe_rectangle(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, pen: &PenDraw) -> Result<(), End> {
    let (l, t, r, b) = (area.left, area.top, area.right, area.bottom);
    let pen_width = i64::from(pen.width);
    let brush = selected_brush(ctx, &target.dc)?;
    if !matches!(brush, Brush::Hollow) {
        let area = Area {
            left: l.saturating_add(pen_width),
            top: t.saturating_add(pen_width),
            right: r.saturating_sub(pen_width),
            bottom: b.saturating_sub(pen_width),
        };
        fill_shape(ctx, api, target, area, brush)?;
    }
    let width_px = r.saturating_sub(l);
    let height_px = b.saturating_sub(t);
    let half = pen_width.saturating_mul(8);
    // ペンの中心線の 28.4 の位置: 始まりの辺から半分だけ内へ (after) か、終わりの辺から半分だけ内へ。
    let after = |value: i64| value.checked_mul(16).and_then(|v| v.checked_add(half)).ok_or(state("矩形の中心線"));
    let before = |value: i64| value.checked_mul(16).and_then(|v| v.checked_sub(half)).ok_or(state("矩形の中心線"));
    let along = |from: Spot, to: Spot| (Figure { start: from, segments: vec![Segment::Line(to)], closed: false }, Cap::Flat, Join::Miter(10.0));
    let line = if width_px == pen_width && height_px == pen_width {
        Some((Figure { start: (after(l)?, after(t)?), segments: Vec::new(), closed: false }, Cap::Round, Join::Round))
    } else if width_px == pen_width && height_px > pen_width {
        let x = after(l)?;
        Some(along((x, after(t)?), (x, before(b)?)))
    } else if height_px == pen_width && width_px > pen_width {
        let y = after(t)?;
        Some(along((after(l)?, y), (before(r)?, y)))
    } else {
        None
    };
    let height = i64::from(target.pixels.layout().height());
    let rows = match line {
        Some((line, cap, join)) => {
            let loops = match Nib::new(pen.width, cap, join).trace(&line) {
                Ok(loops) => loops,
                Err(why) => return Err(unsupported(api, uncut_case(why))),
            };
            scan::polygon_rows(&loops, true, 0..height)
        }
        None => inside_frame_rows(area, pen_width, 0..height),
    };
    fill_fixed_rows_pattern(ctx, target, &rows, &Pattern::Solid(pen.color), Mixing::Alone)
}
