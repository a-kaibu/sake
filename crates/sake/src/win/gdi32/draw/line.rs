//! 線: ペンの画素・ROP2・破線・太いペン・LineTo・Polyline・PolylineTo。
use sake_num::Clamped;
use crate::guest::Va;
use crate::win::args::{Coord, DataLength, Hdc, Number};
use crate::win::division::ceil_div;

use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::division::floor_div;
use crate::win::error::WinError;
use crate::win::gdi32::dash::{Phase, dash_lit, dash_pattern};
use crate::win::gdi32::path::MiterLimit;
use crate::win::gdi32::placement::Start;
use crate::win::gdi32::{Gdi, OPAQUE};
use sake_raster::gdi::figure::{Figure, Segment, Spot, whole};

/// 図形の枠を引く、太さ 1 のペン。PS_NULL なら `None` (枠を引かない)、PS_INSIDEFRAME は太さ 1 まで実線と同じ。
pub(super) fn pen_frame(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas) -> Result<Option<PenDraw>, End> {
    let pen = pen_draw(ctx, api, canvas)?;
    if pen.style == 5 {
        return Ok(None);
    }
    if pen.width > 1 {
        return Err(unsupported(api, Gdi32Case::WidePen));
    }
    if pen.style & 0x0001_0000 != 0 {
        return Err(unsupported(api, Gdi32Case::GeometricPen));
    }
    Ok(Some(pen))
}

/// 線を引くペン: 転送先の形式の色と線の種類。
pub(super) struct PenDraw {
    /// 転送先の画素の値の色。
    pub(super) color: u32,
    /// 線の種類 (CreatePen なら 0 から 6、ExtCreatePen ならキャップ・ジョイン・幾何の印も)。
    pub(super) style: u32,
    /// 太さ (0 は 1 画素と同じ)。
    pub(super) width: u32,
    /// ExtCreatePen で作ったペンなら真 (消灯の画素に背景を塗らない)。
    pub(super) ext: bool,
}

impl PenDraw {
    /// 1 画素の実線か。
    const fn thin_solid(&self) -> bool {
        matches!((self.style & 0xF, self.width), (0, 0 | 1))
    }
}

/// DC のペンを描画に使い、色を転送先の形式にし、線の種類とともに返す。
pub(super) fn pen_draw(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas) -> Result<PenDraw, End> {
    let target = canvas.target();
    ctx.dll_mut().dc_state_mut(canvas.dc()).ok_or(state("DC が無い"))?.pen.apply();
    let Some(pen) = ctx.dll().pen_on(&target.dc) else {
        return Ok(PenDraw { color: 0, style: 0, width: 0, ext: false });
    };
    let raw = solid_raw(target.color(ctx.dll(), api, pen.color)?, target.pixels.layout().depth(), target.pixels.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?;
    Ok(PenDraw { color: raw, style: pen.style, width: pen.width, ext: pen.ext })
}

/// ペンの混ぜ方 (ROP2): ペンと転送先のビットごとの組合せ。実機で測った規則 (guest/gdiline.golden の x 行)。
pub(in crate::win::gdi32) const fn rop2(mode: u32, pen: u32, dst: u32) -> u32 {
    match mode {
        1 => 0,
        2 => !(pen | dst),
        3 => !pen & dst,
        4 => !pen,
        5 => pen & !dst,
        6 => !dst,
        7 => pen ^ dst,
        8 => !(pen & dst),
        9 => pen & dst,
        10 => !(pen ^ dst),
        11 => dst,
        12 => !pen | dst,
        14 => pen | !dst,
        15 => pen | dst,
        16 | 0 => 0xFFFF_FFFF,
        // 0 も SetROP2 に受理され、白として効く (kikizake lines-32 の rop2-zero で測定)。
        _ => pen,
    }
}

/// 線の画素を 1 つずつ `paint` で書く。終点は含まない (実機で測った規則)。
///
/// 1 画素をペンの色と ROP2 で書く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, i64, i64, u32) -> Result<(), End>)]
pub(super) fn paint_pixel(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, x: i64, y: i64, color: u32) -> Result<(), End> {
    let area = Area { left: x, top: y, right: x.checked_add(1).ok_or(state("図形の画素"))?, bottom: y.checked_add(1).ok_or(state("図形の画素"))? };
    let mode = target.dc.attributes.rop2;
    for part in target.clip.intersect(area).areas() {
        paint(ctx, &target.pixels, *part, |_, _, old| Ok(rop2(mode, color, old)))?;
    }
    Ok(())
}

/// 線の画素の並び (終点は含まない。実機で測った規則: 主な方向に 1 ずつ進め、従う方向は絶対の座標で真ん中ちょうどを下に丸める)。
pub(super) fn line_spots((x0, y0): (i64, i64), (x1, y1): (i64, i64)) -> Result<Vec<(i64, i64)>, End> {
    let dx = x1.checked_sub(x0).ok_or(state("線の長さ"))?;
    let dy = y1.checked_sub(y0).ok_or(state("線の長さ"))?;
    let adx = dx.unsigned_abs();
    let ady = dy.unsigned_abs();
    let major = adx.max(ady);
    let steps = i64::try_from(major).map_err(|_| state("線の長さ"))?;
    if steps == 0 {
        return Ok(Vec::new());
    }
    // 主軸に 1 ずつ進め、従軸の座標は有理数のまま計算して絶対の座標で真ん中ちょうどを
    // 下に丸める (ceil(v − 1/2)。kikizake lines-32 の line-out・line-in の 289+289 本で一致)。
    // 終点は含まない。
    let mut spots = Vec::new();
    for i in 0..steps {
        // 主軸の始点 major・増分 d_major、従軸の始点 minor・増分 d_minor、主軸の長さ length の i 番目の (主, 従)。
        let step = |major: i64, d_major: i64, minor: i64, d_minor: i64, length| -> Result<(i64, i64), End> {
            let along = major.checked_add(d_major.signum().checked_mul(i).ok_or(state("線の画素"))?).ok_or(state("線の画素"))?;
            let den = i64::try_from(length).map_err(|_| state("線の長さ"))?;
            let num = minor.checked_mul(den).and_then(|v| v.checked_add(d_minor.checked_mul(i)?)).ok_or(state("線の画素"))?;
            let across = ceil_div(num.checked_mul(2).and_then(|v| v.checked_sub(den)).ok_or(state("線の画素"))?, den.checked_mul(2).ok_or(state("線の画素"))?);
            Ok((along, across))
        };
        let (x, y) = if adx >= ady {
            step(x0, dx, y0, dy, adx)?
        } else {
            let (y, x) = step(y0, dy, x0, dx, ady)?;
            (x, y)
        };
        spots.push((x, y));
    }
    Ok(spots)
}


/// 太いペンの幅とキャップとジョイン。細い化粧ペンなら `None`。
pub(super) fn wide_pen_spec(api: &'static str, pen: &PenDraw) -> Result<Option<(i64, wide::Cap, wide::Join)>, End> {
    let geometric = pen.style & 0x0001_0000 != 0;
    if pen.width <= 1 && !geometric {
        return Ok(None);
    }
    let kind = pen.style & 0xF;
    if kind != 0 && kind != 6 {
        return Err(unsupported(api, Gdi32Case::DashedWidePen));
    }
    let cap = match pen.style.checked_shr(8).unwrap_or(0) & 3 {
        0 => wide::Cap::Round,
        1 => wide::Cap::Square,
        2 => wide::Cap::Flat,
        _ => return Err(unsupported(api, Gdi32Case::UnmeasuredCap)),
    };
    let join = match pen.style.checked_shr(12).unwrap_or(0) & 3 {
        0 => wide::Join::Round,
        1 => wide::Join::Bevel,
        2 => wide::Join::Miter,
        _ => return Err(unsupported(api, Gdi32Case::UnmeasuredJoin)),
    };
    let width = i64::from(pen.width.max(1)).checked_mul(16).ok_or(state("ペンの幅"))?;
    Ok(Some((width, cap, join)))
}

/// 28.4 の点の開いた折れ線を太いペンで描く。細い化粧ペンなら何もせず `false`。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, &[(i64, i64)], &PenDraw) -> Result<bool, End>)]
pub(super) fn draw_wide_open(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, points: &[(i64, i64)], pen: &PenDraw) -> Result<bool, End> {
    let Some((width, cap, join)) = wide_pen_spec(api, pen)? else {
        return Ok(false);
    };
    if join == wide::Join::Miter && target.dc.attributes.miter != MiterLimit::INITIAL {
        return Err(unsupported(api, Gdi32Case::MiterLimitPen));
    }
    let Some(figures) = wide::widen_open_fixed(points, width, cap, join) else {
        return Err(unsupported(api, Gdi32Case::PenWiderThan6_5));
    };
    let rows = scan::polygon_rows(&figures, true, 0..i64::from(target.pixels.layout().height()));
    fill_fixed_rows_pattern(ctx, target, &rows, &Pattern::Solid(pen.color))?;
    Ok(true)
}

/// 太いペンの widened outline をペンの色で塗る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[Vec<(i64, i64)>], &PenDraw) -> Result<(), End>)]
pub(super) fn fill_wide_figures(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, figures: &[Vec<(i64, i64)>], pen: &PenDraw) -> Result<(), End> {
    let rows = scan::polygon_rows(figures, true, 0..i64::from(target.pixels.layout().height()));
    fill_fixed_rows_pattern(ctx, target, &rows, &Pattern::Solid(pen.color))
}

/// 太い PS_INSIDEFRAME の矩形の枠の行ごとの区間。
///
/// 実機の規則 (insidesweep プローブ): 中心線の両方向の長さが残る限り、枠は外側の矩形へ
/// ちょうどペンの太さだけ入った直角の帯になる。帯同士が重なる小さい矩形では全面を塗る。
pub(super) fn inside_frame_rows(target: &Target, l: i64, t: i64, r: i64, b: i64, pen_width: i64) -> Vec<(i64, Vec<(i64, i64)>)> {
    let height = b.saturating_sub(t);
    let first = t.max(0);
    let last = b.min(i64::from(target.pixels.layout().height()));
    let mut rows = Vec::new();
    for y in first..last {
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
        rows.push((y, spans));
    }
    rows
}

/// 太い PS_INSIDEFRAME の Rectangle を描く。
///
/// 実機の規則 (insidesweep プローブ 864 通り): 中はペンの太さだけ入った矩形。枠は通常、
/// 外側の矩形へ太さだけ入った直角の帯。幅か高さがちょうどペンの太さで中心線が潰れるときは、
/// 残った方向へ平らな端の太い線になる。両方向とも潰れるときは、中心に置いた丸いペンの点になる。
/// 中心線の座標は半幅をそのまま引くので、奇数の太さでは半画素の座標になる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, &PenDraw, i64) -> Result<(), End>)]
pub(super) fn draw_insideframe_rectangle(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, pen: &PenDraw, width: i64) -> Result<(), End> {
    let (l, t, r, b) = (area.left, area.top, area.right, area.bottom);
    let pen_width = width.checked_div(16).ok_or(state("ペンの幅"))?;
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
    let half = width.checked_div(2).ok_or(state("ペンの幅"))?;
    // ペンの中心線の 28.4 の位置: 始まりの辺から半分だけ内へ (after) か、終わりの辺から半分だけ内へ。
    let after = |value: i64| value.checked_mul(16).and_then(|v| v.checked_add(half)).ok_or(state("矩形の中心線"));
    let before = |value: i64| value.checked_mul(16).and_then(|v| v.checked_sub(half)).ok_or(state("矩形の中心線"));
    let widen = |points: &[(i64, i64)], cap, join| wide::widen_open_fixed(points, width, cap, join).ok_or(unsupported(api, Gdi32Case::PenWiderThan6_5));
    let figures = if width_px == pen_width && height_px == pen_width {
        Some(widen(&[(after(l)?, after(t)?)], wide::Cap::Round, wide::Join::Round)?)
    } else if width_px == pen_width && height_px > pen_width {
        let x = after(l)?;
        Some(widen(&[(x, after(t)?), (x, before(b)?)], wide::Cap::Flat, wide::Join::Miter)?)
    } else if height_px == pen_width && width_px > pen_width {
        let y = after(t)?;
        Some(widen(&[(after(l)?, y), (before(r)?, y)], wide::Cap::Flat, wide::Join::Miter)?)
    } else {
        None
    };
    if let Some(figures) = figures {
        fill_wide_figures(ctx, target, &figures, pen)?;
    } else {
        let rows = inside_frame_rows(target, l, t, r, b, pen_width);
        fill_fixed_rows_pattern(ctx, target, &rows, &Pattern::Solid(pen.color))?;
    }
    Ok(())
}

/// 一つの描画の画素の並びを、太さ 1 のペンの線の種類で書く。
///
/// # 契約
/// - 前: `spots` は描画の全ての画素を引く順に並べたもの (面の外の画素も含む)、`canvas` は描ける面
/// - 拒む: 背景の色を決められないか、画素を読み書きできなければ `End`
/// - 後: 灯る画素をペンの色で、消える画素を背景が OPAQUE で CreatePen のペンのときだけ背景の色で書く。DC の位相は `phase` に従って画素の数だけ進む。PS_NULL なら何も書かない @test(sake::guests gdidash::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の画素を書いた後で止まる
///
/// 篩型で絞らない: ハンドルと画素はどの値でも (描く先は呼び出し側が確かめた)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Canvas, &PenDraw, Phase, &[(i64, i64)]) -> Result<(), End>)]
pub(super) fn stroke(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, pen: &PenDraw, phase: Phase, spots: &[(i64, i64)]) -> Result<(), End> {
    let target = canvas.target();
    let start = ctx.dll_mut().dc_state_mut(canvas.dc()).ok_or(state("DC が無い"))?.pen.advance(phase, u32::clamped(spots.len()));
    if pen.style != 5 {
        let pattern = dash_pattern(pen.style);
        // ExtCreatePen で作ったペンは消灯の画素に背景を塗らない (kikizake lines-32 の dash-extpen-opaque)。
        let gap = if !pattern.is_empty() && !pen.ext && target.dc.attributes.mode == OPAQUE {
            let back = target.color(ctx.dll(), api, target.dc.attributes.background)?;
            Some(solid_raw(back, target.pixels.layout().depth(), target.pixels.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?)
        } else {
            None
        };
        for (index, &(x, y)) in spots.iter().enumerate() {
            let color = if dash_lit(pattern, start.wrapping_add(u32::clamped(index))) { Some(pen.color) } else { gap };
            if let Some(color) = color {
                paint_pixel(ctx, target, x, y, color)?;
            }
        }
    }
    Ok(())
}

/// 28.4 の点を順に結ぶ線の画素を、引く順に並べたもの。各線は終点を含まない。
pub(super) fn path_spots(points: &[Spot]) -> Result<Vec<(i64, i64)>, End> {
    let pixel = |at: Spot| Some((floor_div(at.0, 16), floor_div(at.1, 16))).filter(|&pixel| whole(pixel) == at);
    let mut spots = Vec::new();
    for (&from, &to) in points.iter().zip(points.iter().skip(1)) {
        spots.extend(match (pixel(from), pixel(to)) {
            (Some(from), Some(to)) => line_spots(from, to)?,
            _ => giq_line_spots(from, to)?,
        });
    }
    Ok(spots)
}

/// GDI の LineTo: 現在の位置から線を引いて位置を終点にする。
///
/// 実機で測った規則 (guest/gdiline.golden):
/// - 終点の画素は含まない。水平・垂直・斜めとも。位置は終点に移る。
/// - 浅い線は主な方向に 1 ずつ進め、従う方向は絶対の座標で真ん中ちょうどを下に丸める。
/// - DC が NULL なら FALSE。
/// - 位置が弧の終わりなら、1 画素の実線はその点を切り捨てた画素から、他のペンはその点そのものから引く (guest/gdipath.golden の cw・lands)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn line_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y): (Hdc, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "LineTo";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let sink = sink(ctx, API, dc)?;
    match &sink {
        Sink::Path(tape) => {
            let (from, to) = (sink.position(API)?, whole(sink.shift(API)?.point(x.0, y.0)));
            tape.extend(ctx, from, [Segment::Line(to)])?;
        }
        Sink::Canvas(canvas) => {
            let pen = pen_draw(ctx, API, canvas)?;
            let lay = lay(ctx, API, canvas.target(), Drawn::Line(&pen))?;
            let from = match sink.dc().place.start() {
                Start::Device((x, y)) if pen.thin_solid() => whole((floor_div(x, 16), floor_div(y, 16))),
                Start::Device(at) => at,
                Start::Logical([x0, y0]) => whole(lay.point(x0, y0)),
            };
            connect(ctx, API, canvas, &pen, Phase::Onward, &[from, whole(lay.point(x.0, y.0))])?;
        }
    }
    // 位置を終点に (装置の座標ではなく論理のまま)。
    if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc.0)) {
        current.place.reach([x.0, y.0]);
    }
    Ok(Reply::Return(TRUE))
}

/// 記録の途中のパスか DC `dc` のペンで、ゲストの点の列 (番地 `points` の `count` 個) を順に結ぶ。`onward` なら今の位置から始める。
///
/// # 契約
/// - 拒む: DC でないか、測っていないペンか、線を引けない面なら `End`
/// - 後: 読めない点の列なら何も引かず偽。他は隣り合う点の間に終点を含まない線を引いて真。PS_NULL でない太いペンなら、つながった一つの形として塗る @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中の線まで描いたところで止まる
///
/// 篩型で絞らない: 点の列はどの長さでも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, u32, u32), bool) -> Result<bool, End>)]
fn join(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, points, count): (Hdc, u32, u32), onward: bool) -> Result<bool, End> {
    let sink = sink(ctx, api, dc)?;
    let shift = sink.shift(api)?;
    let Some(read) = read_readable_points(ctx, shift, points, count)? else { return Ok(false) };
    let from = sink.position(api)?;
    let read: Vec<Spot> = read.into_iter().map(whole).collect();
    match &sink {
        Sink::Path(tape) => {
            if onward {
                tape.extend(ctx, from, read.into_iter().map(Segment::Line))?;
            } else {
                tape.record(ctx, |path| path.add(Figure::polyline(&read, false)))?;
            }
        }
        Sink::Canvas(canvas) => {
            let pen = pen_draw(ctx, api, canvas)?;
            let spots: Vec<Spot> = onward.then_some(from).into_iter().chain(read).collect();
            connect(ctx, api, canvas, &pen, if onward { Phase::Onward } else { Phase::Afresh }, &spots)?;
        }
    }
    Ok(true)
}

/// 点の数 `count` が `least` より少ないときの答え。
///
/// # 契約
/// - 後: 足りれば `None`。負なら最後のエラーを変えずに、他は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests gdipath::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn too_few(ctx: &mut Ctx<'_, '_, Gdi>, count: DataLength, least: i32) -> Result<Option<Reply>, End> {
    let count = count.0.cast_signed();
    Ok(if count >= least {
        None
    } else if count < 0 {
        Some(Reply::Return(FALSE))
    } else {
        Some(ctx.fail(WinError::INVALID_PARAMETER, FALSE)?)
    })
}

/// gdi32 の Polyline: 点の列をペンで結ぶ。各セグメントは終点を含まず、現在の位置は動かない (実機で測った規則)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn polyline(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "Polyline";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if let Some(reply) = too_few(ctx, count, 2)? {
        return Ok(reply);
    }
    // Polyline の読めない点の列は測っていない。
    if !join(ctx, API, (dc, points.get(), count.0), false)? {
        return Err(unsupported(API, Gdi32Case::UnreadablePoint));
    }
    Ok(Reply::Return(TRUE))
}

/// 隣り合う点をペンで結ぶ。各セグメントは終点を含まない。
///
/// # 契約
/// - 前: `spots` は 28.4 の装置の座標の一つ以上の点、`canvas` は描ける面
/// - 拒む: 点が無いか、`draw_wide_open` か `stroke` の拒むものは `End`
/// - 後: 太いペンなら一つの折れ線の輪郭を塗り、他は隣り合う点の間の線を一つの描画として順に引く @test(sake::guests bmpmake::the_default_host_matches_windows) @test(sake::guests gdidash::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の線を書いた後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (描く先は呼び出し側が確かめた)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Canvas, &PenDraw, Phase, &[(i64, i64)]) -> Result<(), End>)]
fn connect(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, pen: &PenDraw, phase: Phase, spots: &[(i64, i64)]) -> Result<(), End> {
    if pen.style & 0xF != 5 && draw_wide_open(ctx, api, canvas.target(), spots, pen)? {
        return Ok(());
    }
    stroke(ctx, api, canvas, pen, phase, &path_spots(spots)?)
}

/// PolyPolyline の、折れ線ごとの点の数。
///
/// # 契約
/// - 拒む: 2 より少ない点の折れ線があれば `None` @kani(gdi_point_counts) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 後: 並びの順の数 @kani(gdi_point_counts)
///
/// 篩型で絞らない: 数はどの値でも (2 より少なければ断る)
pub(super) fn point_counts(words: &[[u8; 4]]) -> Option<Vec<u32>> {
    let mut lengths = Vec::new();
    let mut short = false;
    for word in words {
        let count = u32::from_le_bytes(*word);
        short |= count < 2;
        lengths.push(count);
    }
    if short { None } else { Some(lengths) }
}

/// gdi32 の PolyPolyline: 点の数の並びで区切った折れ線を、それぞれ Polyline と同じに引く。現在の位置は動かない。
///
/// # 契約
/// - 拒む: DC でない、読めない点と数の並び、`connect` の拒むものは `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE、2 より少ない点の折れ線があれば何も描かずに ERROR_INVALID_PARAMETER で FALSE。点か数が NULL か折れ線が無ければ最後のエラーを変えずに FALSE。他は全ての折れ線を引いて TRUE @test(sake::guests bmpmake::the_default_host_matches_windows) @test(sake::guests gdifault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りるか、前の線を書いた後で止まる
/// - 順序: 全ての数を確かめてから、折れ線を順に引く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, Number)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn poly_polyline(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, counts, lines): (Hdc, Va, Va, Number)) -> Result<Reply, End> {
    const API: &str = "PolyPolyline";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if points.get() == 0 || counts.get() == 0 || lines.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let len = host_len(lines.0).checked_mul(4).ok_or(unsupported(API, Gdi32Case::UnreadablePoint))?;
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), counts, len).or_unsupported(API, Gdi32Case::UnreadablePoint)?;
    let Some(lengths) = point_counts(bytes.as_chunks::<4>().0) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    let sink = sink(ctx, API, dc)?;
    let shift = sink.shift(API)?;
    let mut at = points;
    for count in lengths {
        let spots: Vec<Spot> = read_points(ctx, API, shift, at.get(), count)?.into_iter().map(whole).collect();
        match &sink {
            Sink::Path(tape) => tape.record(ctx, |path| path.add(Figure::polyline(&spots, false)))?,
            Sink::Canvas(canvas) => {
                let pen = pen_draw(ctx, API, canvas)?;
                connect(ctx, API, canvas, &pen, Phase::Afresh, &spots)?;
            }
        }
        at = count.checked_mul(8).and_then(|len| at.checked_add(len)).ok_or(unsupported(API, Gdi32Case::UnreadablePoint))?;
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の PolylineTo: 今の位置から点の列までペンで結び、位置は最後の点に移る。
///
/// # 契約
/// - 拒む: DC でない、読めない点の列、`target` か `connect` の拒むものは `End`
/// - 後: 点の数が負なら FALSE、0 なら何もせず TRUE。他は今の位置から隣り合う点をペンで結び (記録の途中ならパスへ足し)、位置を最後の点 (論理の座標) にして TRUE @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点の列を読むために借りるか、`connect` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn polyline_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "PolylineTo";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if count.0.cast_signed() < 0 {
        return Ok(Reply::Return(FALSE));
    }
    if count.0 == 0 {
        return Ok(Reply::Return(TRUE));
    }
    // 読めない点の列はエラーを変えずに FALSE で、位置も動かない (guest/gdibadptr.golden の plto)。
    if !join(ctx, API, (dc, points.get(), count.0), true)? {
        return Ok(Reply::Return(FALSE));
    }
    // 位置は最後の点の論理の座標。
    let last_index = count.0.checked_sub(1).ok_or(state("点の列"))?;
    set_position_to_point(ctx, API, dc.0, points.get(), last_index)?;
    Ok(Reply::Return(TRUE))
}
