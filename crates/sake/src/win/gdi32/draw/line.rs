//! 線: ペンの画素・ROP2・破線・太いペン・LineTo・Polyline・PolylineTo。
use crate::win::division::ceil_div;

use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// 図形の枠を引くペンの色。PS_NULL なら `None` (枠を引かない)、PS_INSIDEFRAME は太さ 1 まで実線と同じ。
///
/// # 契約
/// - 拒む: 破線 (1 から 4 と 8) か太いペンか幾何のペン、色表が空の 8 ビット以下の DIB なら `End`
/// - 後: 枠の色 (PS_NULL なら `None`、PS_INSIDEFRAME は実線の色)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, &Pixels, &DcState) -> Result<Option<u32>, End>)]
pub(super) fn pen_frame(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, pixels: &Pixels, dc: &DcState) -> Result<Option<u32>, End> {
    let pen = pen_draw(ctx, api, pixels, dc)?;
    if pen.style == 5 {
        return Ok(None);
    }
    if pen.width > 1 {
        return Err(unsupported(api, Gdi32Case::WidePen));
    }
    if pen.style & 0x0001_0000 != 0 {
        return Err(unsupported(api, Gdi32Case::GeometricPen));
    }
    if pen.style != 0 && pen.style != 6 {
        return Err(unsupported(api, Gdi32Case::DashedPenFrame));
    }
    Ok(Some(pen.color))
}

/// 線を引くペン: 転送先の形式の色と線の種類。
///
/// # 契約
/// - 拒む: 太いペン、色表が空の 8 ビット以下の DIB なら `End`
/// - 後: ペンの COLORREF の転送先の画素の値と、ペンの線の種類 (0 から 6)
pub(in crate::win::gdi32) struct PenDraw {
    /// 転送先の画素の値の色。
    pub(crate) color: u32,
    /// 線の種類 (CreatePen なら 0 から 6、ExtCreatePen ならキャップ・ジョイン・幾何の印も)。
    pub(crate) style: u32,
    /// 太さ (0 は 1 画素と同じ)。
    pub(crate) width: u32,
    /// ExtCreatePen で作ったペンなら真 (消灯の画素に背景を塗らない)。
    pub(crate) ext: bool,
}

/// ペンの色を転送先の形式にし、線の種類とともに返す。
///
/// # 契約
/// - 拒む: 太いペン、色表が空の 8 ビット以下の DIB なら `End`
/// - 後: ペンの COLORREF の転送先の画素の値と線の種類
pub(in crate::win::gdi32) fn pen_draw(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, pixels: &Pixels, dc: &DcState) -> Result<PenDraw, End> {
    let Some(pen) = ctx.dll().pen(dc.pen) else {
        return Ok(PenDraw { color: 0, style: 0, width: 0, ext: false });
    };
    let byte = |shift: u32| u8::try_from(pen.color.checked_shr(shift).unwrap_or(0) & 0xFF).unwrap_or(0);
    let color = Rgb { red: byte(0), green: byte(8), blue: byte(16) };
    let raw = to_raw(color, pixels.layout().depth(), pixels.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?;
    Ok(PenDraw { color: raw, style: pen.style, width: pen.width, ext: pen.ext })
}

/// ペンの混ぜ方 (ROP2): ペンと転送先のビットごとの組合せ。実機で測った規則 (guest/gdiline.golden の x 行)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 混ぜた値 (1 BLACK から 16 WHITE の 2 項の真理値表)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> u32)]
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
///
/// # 契約
/// - 前: `target` は用意済み
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 画素を書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, i64, i64, u32) -> Result<(), End>)]
pub(super) fn paint_pixel(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, x: i64, y: i64, color: u32) -> Result<(), End> {
    let area = Area { left: x, top: y, right: x.checked_add(1).ok_or(state("図形の画素"))?, bottom: y.checked_add(1).ok_or(state("図形の画素"))? };
    let mode = target.dc.attributes.rop2;
    for part in target.clip.intersect(area).areas() {
        paint(ctx, &target.pixels, *part, |_, _, old| Ok(rop2(mode, color, old)))?;
    }
    Ok(())
}

/// # 契約
/// - 前: `target` は用意済み
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: (x0,y0) から (x1,y1) へ、終点を含まずに進めた画素を色で書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, (i64, i64), (i64, i64), u32) -> Result<(), End>)]
pub(super) fn draw_line(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, (x0, y0): (i64, i64), (x1, y1): (i64, i64), color: u32) -> Result<(), End> {
    for (x, y) in line_spots((x0, y0), (x1, y1))? {
        paint_pixel(ctx, target, x, y, color)?;
    }
    Ok(())
}

/// 線の画素の並び (終点は含まない。実機で測った規則: 主な方向に 1 ずつ進め、従う方向は絶対の座標で真ん中ちょうどを下に丸める)。
///
/// # 契約
/// - 拒む: 座標の引き算や歩みがあふれれば `End`
/// - 後: 始点から終点の手前までの画素の並び (同じ点なら空)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn((i64, i64), (i64, i64)) -> Result<Vec<(i64, i64)>, End>)]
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


/// 化粧ペンで引く図形の枠の種類。破線・実線の色・枠なし (PS_NULL) のどれか。
pub(in crate::win::gdi32) enum CosmeticFrame {
    /// PS_NULL — 枠を引かない。
    Hollow,
    /// 実線の枠の色 (転送先の画素の値)。
    Solid(u32),
    /// 破線の枠 — 位相の規則は図形ごとに違う。
    Dashed,
}

/// 図形の枠を引く化粧ペンの種類。太いペンと幾何のペンは測っていないので拒む。
///
/// # 契約
/// - 拒む: 太いペンか幾何のペンなら `End`
/// - 後: 枠の種類 (PS_NULL なら `Hollow`、破線なら `Dashed`、他は実線の色)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, &PenDraw) -> Result<CosmeticFrame, End>)]
pub(in crate::win::gdi32) fn cosmetic_frame(api: &'static str, pen: &PenDraw) -> Result<CosmeticFrame, End> {
    if pen.width > 1 {
        return Err(unsupported(api, Gdi32Case::WidePen));
    }
    if pen.style & 0x0001_0000 != 0 {
        return Err(unsupported(api, Gdi32Case::GeometricPen));
    }
    if pen.style == 5 {
        return Ok(CosmeticFrame::Hollow);
    }
    if !dash_pattern(pen.style).is_empty() {
        return Ok(CosmeticFrame::Dashed);
    }
    Ok(CosmeticFrame::Solid(pen.color))
}

/// 破線の模様 (点灯・消灯の画素数の並び。kikizake lines の golden/lines-32 で実機から測った規則)。
///
/// # 契約
/// - 後: PS_DASH 1 は 18・6、PS_DOT 2 は 3・3、PS_DASHDOT 3 は 9・6・3・6、PS_DASHDOTDOT 4 は 9・3・3・3・3・3。他は空
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> &[u32])]
pub(super) const fn dash_pattern(style: u32) -> &'static [u32] {
    match style {
        1 => &[18, 6],
        2 => &[3, 3],
        3 => &[9, 6, 3, 6],
        4 => &[9, 3, 3, 3, 3, 3],
        8 => &[1, 1],
        _ => &[],
    }
}

/// 破線の位相 `phase` (進んだ画素数) で画素が灯くか。点灯と消灯の帯を繰り返す。
///
/// # 契約
/// - 前: `pattern` は点灯・消灯の画素数の交互の並び (点灯から始まる)、空でない
/// - 拒む: なし
/// - 後: 位相の画素が点灯の帯にあれば真
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[u32], u32) -> bool)]
pub(super) fn dash_lit(pattern: &[u32], phase: u32) -> bool {
    let period: u32 = pattern.iter().sum();
    if period == 0 {
        return true;
    }
    let mut rest = phase.checked_rem(period).unwrap_or(0);
    for (index, run) in pattern.iter().enumerate() {
        if rest < *run {
            return index % 2 == 0;
        }
        rest = rest.saturating_sub(*run);
    }
    true
}

/// 太いペンの幅とキャップとジョイン。細い化粧ペンなら `None`。
///
/// # 契約
/// - 拒む: 破線の太いペン、測っていないキャップかジョインの値なら `End`
/// - 後: 太いか幾何のペンなら 28.4 の幅とキャップとジョイン。細い化粧ペンなら `None`
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, &PenDraw) -> Result<Option<(i64, wide::Cap, wide::Join)>, End>)]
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

/// 開いた折れ線を太いペンで描く。細い化粧ペンなら何もせず `false`。
///
/// # 契約
/// - 前: `points` は装置の座標。`pen` は PS_NULL でない
/// - 拒む: 破線か 6.5 画素以上の太いペン、帯を読み書きできなければ `End`
/// - 後: 太いか幾何のペンなら、widened outline を WINDING で走査してペンの色と ROP2 で塗り `true`
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, &[(i64, i64)], &PenDraw) -> Result<bool, End>)]
pub(super) fn draw_wide_open(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, points: &[(i64, i64)], pen: &PenDraw) -> Result<bool, End> {
    let Some((width, cap, join)) = wide_pen_spec(api, pen)? else {
        return Ok(false);
    };
    let mut fixed = Vec::new();
    for &(x, y) in points {
        fixed.push((x.checked_mul(16).ok_or(state("太いペンの座標"))?, y.checked_mul(16).ok_or(state("太いペンの座標"))?));
    }
    let Some(figures) = wide::widen_open_fixed(&fixed, width, cap, join) else {
        return Err(unsupported(api, Gdi32Case::PenWiderThan6_5));
    };
    let rows = fixed_polygon_rows(&figures, true, 0..i64::from(target.pixels.layout().height()));
    fill_fixed_rows_pattern(ctx, target, &rows, &Pattern::Solid(pen.color))?;
    Ok(true)
}

/// 太いペンの widened outline をペンの色で塗る。
///
/// # 契約
/// - 前: `figures` は 28.4 の閉じた輪郭。`pen` は PS_NULL でない
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 輪郭を WINDING で走査し、DC の ROP2 で塗る
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[Vec<(i64, i64)>], &PenDraw) -> Result<(), End>)]
pub(super) fn fill_wide_figures(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, figures: &[Vec<(i64, i64)>], pen: &PenDraw) -> Result<(), End> {
    let rows = fixed_polygon_rows(figures, true, 0..i64::from(target.pixels.layout().height()));
    fill_fixed_rows_pattern(ctx, target, &rows, &Pattern::Solid(pen.color))
}

/// 太い PS_INSIDEFRAME の矩形の枠の行ごとの区間。
///
/// 実機の規則 (insidesweep プローブ): 中心線の両方向の長さが残る限り、枠は外側の矩形へ
/// ちょうどペンの太さだけ入った直角の帯になる。帯同士が重なる小さい矩形では全面を塗る。
///
/// # 契約
/// - 前: `l < r`, `t < b`。`pen_width` は画素の太さ
/// - 拒む: なし
/// - 後: 装置の行ごとの `[左, 右)` の区間。行は表面の範囲だけ
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Target, i64, i64, i64, i64, i64) -> Vec<(i64, Vec<(i64, i64)>)>)]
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
///
/// # 契約
/// - 前: `area` は空でない装置の座標の矩形。`width` は 28.4 のペンの幅。`pen` は PS_INSIDEFRAME
/// - 拒む: 6.5 画素以上の太いペン、座標の計算か帯の読み書きが失敗すれば `End`
/// - 後: 中をブラシで、枠をペンの色と ROP2 で塗る
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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

/// 矩形の枠を破線で描く。右上の角の画素から位相 0 で始まり、反時計回りに進む連続した破線
/// (membad プローブの dashrect/dashpos で実機から測った規則)。角の画素は一度だけ数える。
///
/// # 契約
/// - 前: `target` は用意済み。l < r・t < b
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 枠の画素のうち破線の灯くものをペンの色で書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, (i64, i64, i64, i64), &[u32], u32) -> Result<(), End>)]
pub(super) fn draw_dashed_frame(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, box_: (i64, i64, i64, i64), pattern: &[u32], color: u32) -> Result<(), End> {
    let (l, t, r, b) = box_;
    let w = r.saturating_sub(l);
    let h = b.saturating_sub(t);
    let total = w.saturating_mul(2).saturating_add(h.saturating_mul(2)).saturating_sub(4);
    let mut phase = 0u32;
    for d in 0..total {
        let lit = dash_lit(pattern, phase);
        phase = phase.wrapping_add(1);
        if !lit {
            continue;
        }
        let (x, y) = if d < w {
            (r.saturating_sub(1).saturating_sub(d), t)
        } else if d < w.saturating_add(h).saturating_sub(1) {
            (l, t.saturating_add(d).saturating_sub(w).saturating_add(1))
        } else if d < w.saturating_mul(2).saturating_add(h).saturating_sub(2) {
            (l.saturating_add(d).saturating_sub(w).saturating_sub(h).saturating_add(2), b.saturating_sub(1))
        } else {
            (r.saturating_sub(1), b.saturating_sub(2).saturating_sub(d.saturating_sub(w.saturating_mul(2).saturating_add(h).saturating_sub(2))))
        };
        paint_pixel(ctx, target, x, y, color)?;
    }
    Ok(())
}

/// 閉じた頂点の並びの枠を破線のペンで引く。位相は最初の頂点から 0 で始まり、線分の間だけ連続する。
/// 終わりの位相を返す — 実機は多角形の破線の終わりの位相を DC に書き戻す (gdidash プローブの pgadv)。
///
/// # 契約
/// - 拒む: 線の画素の計算か帯を読み書きできなければ `End`
/// - 後: 閉じる辺を含めて一周、ペンの規則で引き、終わりの位相を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[(i64, i64)], &PenDraw) -> Result<u32, End>)]
pub(super) fn draw_dashed_loop(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, verts: &[(i64, i64)], pen: &PenDraw) -> Result<u32, End> {
    let mut phase = 0u32;
    let n = verts.len();
    for i in 0..n {
        let next = if i.checked_add(1) == Some(n) { 0 } else { i.checked_add(1).unwrap_or(0) };
        let (Some(&from), Some(&to)) = (verts.get(i), verts.get(next)) else { continue };
        phase = draw_styled_line(ctx, target, from, to, pen, phase)?;
    }
    Ok(phase)
}

/// 線の画素をペンの線の種類で書く。破線の位相は始点の `start` から画素ごとに 1 進み、終わりの位相を返す。
/// 消灯の画素は、背景が OPAQUE なら背景の色で塗る (kikizake lines の style-* で実機から測った規則)。
/// 位相の始まりと書き戻しは種類ごとに違う (gdidash プローブで実機から測った規則):
/// LineTo・PolylineTo は DC の位相に続けて終わりを書き戻し、Polyline・多角形の枠は 0 から
/// 始めて終わりを書き戻す。矩形の枠は右上の角から反時計回りに一周するだけで書き戻さない。
///
/// # 契約
/// - 前: `target` は用意済み、`start` は始点の位相
/// - 拒む: `line_spots` か帯を読み書きできなければ `End`
/// - 後: 画素を線の種類で書いて、終わりの位相 (始点 + 画素数) を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, (i64, i64), (i64, i64), &PenDraw, u32) -> Result<u32, End>)]
pub(super) fn draw_styled_line(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, (x0, y0): (i64, i64), (x1, y1): (i64, i64), pen: &PenDraw, start: u32) -> Result<u32, End> {
    let spots = line_spots((x0, y0), (x1, y1))?;
    let pattern = dash_pattern(pen.style);
    if pen.style == 5 {
        // PS_NULL: 何も描かない (位置は呼び出し側が動かす)。
        return Ok(start);
    }
    if pattern.is_empty() {
        // 実線 (PS_INSIDEFRAME は線では実線と同じ)。
        for (x, y) in spots {
            paint_pixel(ctx, target, x, y, pen.color)?;
        }
        return Ok(start);
    }
    paint_dashed_spots(ctx, target, &spots, pen, start)
}

/// 破線の画素の列を位相 `start` から順に書き、終わりの位相を返す。
/// 消灯の画素は、背景が OPAQUE なら背景の色で塗る (kikizake lines の style-* で実機から測った規則)。
///
/// # 契約
/// - 前: `target` は用意済み、ペンは破線 (模様は空でない)
/// - 拒む: 色表が空の 8 ビット以下の DIB、帯を読み書きできなければ `End`
/// - 後: 画素を破線の規則で書き、終わりの位相 (始点 + 画素数) を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[(i64, i64)], &PenDraw, u32) -> Result<u32, End>)]
pub(super) fn paint_dashed_spots(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, spots: &[(i64, i64)], pen: &PenDraw, start: u32) -> Result<u32, End> {
    let pattern = dash_pattern(pen.style);
    let mode = target.dc.attributes.mode;
    let byte = |shift: u32| u8::try_from(target.dc.attributes.background.checked_shr(shift).unwrap_or(0) & 0xFF).unwrap_or(0);
    let back = Rgb { red: byte(0), green: byte(8), blue: byte(16) };
    let back = to_raw(back, target.pixels.layout().depth(), target.pixels.palette()).ok_or(unsupported("LineTo", Gdi32Case::DibEmptyColorTable))?;
    // ExtCreatePen で作ったペン (と PS_ALTERNATE) は消灯の画素に背景を塗らない。
    // 塗るのは CreatePen で作った破線の 1..=4 だけ (kikizake lines-32 の style-7/8 群で測定)。
    let gaps_have_background = pen.style != 8 && !pen.ext;
    for (index, (x, y)) in spots.iter().enumerate() {
        let phase = start.saturating_add(u32::try_from(index).unwrap_or(u32::MAX));
        if dash_lit(pattern, phase) {
            paint_pixel(ctx, target, *x, *y, pen.color)?;
        } else if mode == 2 && gaps_have_background {
            paint_pixel(ctx, target, *x, *y, back)?;
        }
    }
    let steps = u32::try_from(spots.len()).unwrap_or(u32::MAX);
    Ok(start.saturating_add(steps))
}

/// GDI の LineTo: 現在の位置から線を引いて位置を終点にする。
///
/// 実機で測った規則 (guest/gdiline.golden):
/// - 終点の画素は含まない。水平・垂直・斜めとも。位置は終点に移る。
/// - 浅い線は主な方向に 1 ずつ進め、従う方向は絶対の座標で真ん中ちょうどを下に丸める。
/// - DC が NULL なら FALSE。
///
/// # 契約
/// - 拒む: DC でない、実線でないか太いペン、色表が空の DIB、帯を読み書きできなければ `End`
/// - 後: 測った規則で線を引き位置を終点にして TRUE。DC が NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn line_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "LineTo";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if crate::win::gdi32::path::is_recording(ctx, dc) {
        // パスの記録 — 点が無ければ今の位置からの線の先頭 (MOVETO) を足す
        let empty = ctx.dll().dc_ref(Hgdi(dc)).is_some_and(|state| state.path.as_ref().is_some_and(|path| path.points.is_empty()));
        if empty && let Some(state) = ctx.dll().dc_ref(Hgdi(dc)) {
            let (px, py) = (state.attributes.position[0], state.attributes.position[1]);
            crate::win::gdi32::path::record_point(ctx, dc, px, py, crate::win::gdi32::path::PT_MOVETO);
        }
        crate::win::gdi32::path::record_point(ctx, dc, x.cast_signed(), y.cast_signed(), crate::win::gdi32::path::PT_LINETO);
        if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
            current.attributes.position = [x.cast_signed(), y.cast_signed()];
        }
        return Ok(Reply::Return(TRUE));
    }
    let target = draw_target(ctx, API, dc)?;
    let pen = pen_draw(ctx, API, &target.pixels, &target.dc)?;
    let (x0, y0) = target.dc.device(target.dc.attributes.position[0], target.dc.attributes.position[1]);
    let (x1, y1) = target.dc.device(x.cast_signed(), y.cast_signed());
    let wide = pen.style & 0xF != 5 && draw_wide_open(ctx, API, &target, &[(x0, y0), (x1, y1)], &pen)?;
    let mut dash = target.dc.attributes.dash;
    if !wide {
        // 実機: LineTo の破線は DC の位相から始まり、終わりの位相を DC に書き戻す
        // (gdidash プローブの chain/pltback — 線をまたいで位相が続く)。
        dash = draw_styled_line(ctx, &target, (x0, y0), (x1, y1), &pen, dash)?;
    }
    // 位置を終点に (装置の座標ではなく論理のまま)。
    if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
        current.attributes.position = [x.cast_signed(), y.cast_signed()];
        current.attributes.dash = dash;
    }
    Ok(Reply::Return(TRUE))
}

/// gdi32 の Polyline: 点の列をペンで結ぶ。各セグメントは終点を含まず、現在の位置は動かない (実機で測った規則)。
///
/// # 契約
/// - 拒む: DC でない、`target` か `draw_line` の拒むものは `End`
/// - 後: 点が 2 つ未満なら FALSE。そうでなければ隣り合う点をペンで結んで TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点の列を読むために借りるか、`draw_line` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn polyline(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "Polyline";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if count < 2 {
        return Ok(Reply::Return(FALSE));
    }
    if crate::win::gdi32::path::is_recording(ctx, dc) {
        crate::win::gdi32::pathrec::record_polyline(ctx, dc, points, count, false);
        return Ok(Reply::Return(TRUE));
    }
    let target = draw_target(ctx, API, dc)?;
    let pen = pen_draw(ctx, API, &target.pixels, &target.dc)?;
    let Some(spots) = read_points(ctx, API, &target, points, count)? else {
        return Ok(Reply::Return(FALSE));
    };
    let wide = pen.style & 0xF != 5 && draw_wide_open(ctx, API, &target, &spots, &pen)?;
    if !wide {
        // 実機: 折れ線の破線は DC の位相に関わらず 0 から始まり、線分の間だけ連続するが、
        // 終わりの位相は DC に書き戻す (gdidash プローブの plcont/pladv)。
        let mut iter = spots.iter();
        let mut prev = *iter.next().ok_or(state("点の列"))?;
        let mut phase = 0u32;
        for next in iter {
            phase = draw_styled_line(ctx, &target, prev, *next, &pen, phase)?;
            prev = *next;
        }
        if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
            current.attributes.dash = phase;
        }
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の PolylineTo: 今の位置から点の列までペンで結び、位置は最後の点に移る。
///
/// # 契約
/// - 拒む: DC でない、`target` か `draw_line` の拒むものは `End`
/// - 後: 点が 1 つも無ければ FALSE。そうでなければ今の位置から隣り合う点をペンで結び、位置を最後の点 (論理の座標) にして TRUE @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点の列を読むために借りるか、`draw_line` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn polyline_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "PolylineTo";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if count < 1 {
        return Ok(Reply::Return(FALSE));
    }
    if crate::win::gdi32::path::is_recording(ctx, dc) {
        crate::win::gdi32::pathrec::record_polyto(ctx, dc, points, count, false);
        // 位置は最後の点に移る
        crate::win::gdi32::pathrec::set_position_to_point(ctx, dc, points, count.saturating_sub(1));
        return Ok(Reply::Return(TRUE));
    }
    let target = draw_target(ctx, API, dc)?;
    let pen = pen_draw(ctx, API, &target.pixels, &target.dc)?;
    let Some(spots) = read_points(ctx, API, &target, points, count)? else {
        return Ok(Reply::Return(FALSE));
    };
    let start = target.dc.attributes.position;
    let (sx, sy) = target.dc.device(start[0], start[1]);
    let mut whole = vec![(sx, sy)];
    whole.extend(spots.iter().copied());
    let wide = pen.style & 0xF != 5 && draw_wide_open(ctx, API, &target, &whole, &pen)?;
    if !wide {
        // 実機: PolylineTo の破線は DC の位相から始まり (LineTo と同じ)、終わりを書き戻す
        // (gdidash プローブの pltstart/pltback)。
        let mut prev = (sx, sy);
        let mut phase = target.dc.attributes.dash;
        for next in &spots {
            phase = draw_styled_line(ctx, &target, prev, *next, &pen, phase)?;
            prev = *next;
        }
        if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
            current.attributes.dash = phase;
        }
    }
    // 位置は最後の点の論理の座標。
    let last_index = count.checked_sub(1).ok_or(state("点の列"))?;
    set_position_to_point(ctx, API, dc, points, last_index)?;
    Ok(Reply::Return(TRUE))
}
