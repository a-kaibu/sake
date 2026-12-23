//! FillRgn・PaintRgn・InvertRgn・FrameRgn の描画先と領域の扱い。

use crate::win::cases::Gdi32Case;
use super::{Area, Brush, DcState, End, Hgdi, Mode, PATCOPY, Region, Reply, Target, combine_scanline, fill, paint, selected_brush, state, draw_target, unsupported};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// # 契約
/// - 拒む: DC か領域でないハンドル、描画先を用意できなければ `End`
/// - 後: どちらかが NULL なら None。それ以外は描画先と論理座標の領域を返す
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32, u32) -> Result<Option<(Target, &Region)>, End>)]
fn region_target<'a>(ctx: &'a Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, rgn: u32) -> Result<Option<(Target, &'a Region)>, End> {
    if dc == 0 || rgn == 0 {
        return Ok(None);
    }
    let target = draw_target(ctx, api, dc)?;
    let region = ctx.dll().region(Hgdi(rgn)).ok_or(unsupported(api, Gdi32Case::NotRegion))?;
    Ok(Some((target, region)))
}

/// # 契約
/// - 拒む: i32 の範囲に丸めた座標を変換できなければ `End`
/// - 後: DC が受け取る i32 の範囲に収めた論理座標
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64) -> Result<i32, End>)]
fn logical_coord(value: i64) -> Result<i32, End> {
    i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).map_err(|_| state("領域の座標"))
}

/// 描き始める前に領域の全矩形を装置座標に変換する。
///
/// # 契約
/// - 拒む: 論理座標を変換できなければ `End`
/// - 後: 各矩形の両端を装置座標に直した列
fn region_device_areas(dc: &DcState, region: &Region) -> Result<Vec<Area>, End> {
    let mut out = Vec::with_capacity(region.areas().len());
    for area in region.areas() {
        let (x0, y0) = dc.device(logical_coord(area.left)?, logical_coord(area.top)?);
        let (x1, y1) = dc.device(logical_coord(area.right)?, logical_coord(area.bottom)?);
        out.push(Area { left: x0, top: y0, right: x1, bottom: y1 });
    }
    Ok(out)
}

/// # 契約
/// - 拒む: 無効な DC・領域・ブラシ、`fill` の拒むものは `End`
/// - 後: 指定したブラシ、指定がなければ選択中のブラシで領域を PATCOPY して 1。DC か領域が NULL なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `fill` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, Option<Hgdi>) -> Result<Reply, End>)]
fn fill_region(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, rgn: u32, brush: Option<Hgdi>) -> Result<Reply, End> {
    let Some((target, region)) = region_target(ctx, api, dc, rgn)? else {
        return Ok(Reply::Return(0));
    };
    let brush = match brush {
        Some(handle) => ctx.dll().brush_on(&target.dc, handle).ok_or(unsupported(api, Gdi32Case::NotBrush))?,
        None => selected_brush(ctx, &target.dc)?,
    };
    for area in region_device_areas(&target.dc, region)? {
        fill(ctx, api, &target, area, brush, PATCOPY)?;
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 拒む: DC でない、領域でないかブラシでないハンドル、`fill` の拒むものは `End`
/// - 後: 領域の矩形を論理の座標から装置の座標にし、ブラシで PATCOPY して 1。NULL なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `fill` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn fill_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rgn, brush): (u32, u32, u32)) -> Result<Reply, End> {
    fill_region(ctx, "FillRgn", dc, rgn, Some(Hgdi(brush)))
}

/// # 契約
/// - 拒む: DC でない、領域でないハンドル、`fill` の拒むものは `End`
/// - 後: 領域を DC の選んであるブラシで PATCOPY して 1。NULL なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `fill` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn paint_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rgn): (u32, u32)) -> Result<Reply, End> {
    fill_region(ctx, "PaintRgn", dc, rgn, None)
}

/// # 契約
/// - 拒む: DC でない、領域でないハンドル、帯を読み書きできなければ `End`
/// - 後: 領域の画素を反転して 1。NULL なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn invert_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rgn): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "InvertRgn";
    let Some((target, region)) = region_target(ctx, API, dc, rgn)? else {
        return Ok(Reply::Return(0));
    };
    for device_area in region_device_areas(&target.dc, region)? {
        for &part in target.clip.intersect(device_area).areas() {
            paint(ctx, &target.pixels, part, |_, _, old| Ok(!old))?;
        }
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 拒む: DC でない、領域でないかブラシでないハンドル、帯を読み書きできなければ `End`
/// - 後: 領域の縁をブラシで塗って 1。縁は領域の画素で、左右 w・上下 h 以内の近傍に領域の外があるもの (guest/gdirgn2.golden)。NULL なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn frame_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rgn, brush, w, h): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "FrameRgn";
    let Some((target, region)) = region_target(ctx, API, dc, rgn)? else {
        return Ok(Reply::Return(0));
    };
    let brush = ctx.dll().brush_on(&target.dc, Hgdi(brush)).ok_or(unsupported(API, Gdi32Case::NotBrush))?;
    if matches!(brush, Brush::Hollow) {
        return Err(unsupported(API, Gdi32Case::RopWithHollowBrush));
    }
    for area in region_device_areas(&target.dc, &frame_of(region, i64::from(w.cast_signed()), i64::from(h.cast_signed())))? {
        fill(ctx, API, &target, area, brush, PATCOPY)?;
    }
    Ok(Reply::Return(1))
}

/// 領域 `region` の、左右 `w`・上下 `h` の太さの縁。
///
/// # 契約
/// - 後: 領域の点で、左右 `w`・上下 `h` 以内に領域の外の点があるもの。どちらかが負なら空 @test(the_frame_is_the_points_near_the_outside) @test(sake::guests patshape::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 太さはどの値でも (負なら縁が無い)
#[flux_rs::spec(fn(&Region, i64, i64) -> Region)]
fn frame_of(region: &Region, w: i64, h: i64) -> Region {
    let Some(bounds) = region.bounds() else { return Region::default() };
    if w < 0 || h < 0 {
        return Region::default();
    }
    let grown = |area: &Area, w: i64, h: i64| Area {
        left: area.left.saturating_sub(w),
        top: area.top.saturating_sub(h),
        right: area.right.saturating_add(w),
        bottom: area.bottom.saturating_add(h),
    };
    let outside = combine_scanline(&[grown(&bounds, 1, 1)], region.areas(), Mode::Diff);
    let mut near = Vec::new();
    for area in outside.areas() {
        near.push(grown(area, w, h));
    }
    let near = combine_scanline(&near, &[], Mode::Or);
    combine_scanline(region.areas(), near.areas(), Mode::And)
}

#[cfg(test)]
mod tests {
    use super::{Area, Mode, Region, combine_scanline, frame_of};

    #[test]
    fn the_frame_is_the_points_near_the_outside() {
        let area = |left, top, right, bottom| Area { left, top, right, bottom };
        let solid = combine_scanline(&[area(0, 0, 9, 5), area(4, 3, 14, 12), area(-3, 7, 2, 10)], &[], Mode::Or);
        let region = combine_scanline(solid.areas(), &[area(6, 5, 9, 7)], Mode::Diff);
        for (w, h) in [(0, 0), (1, 1), (2, 1), (0, 2), (3, 0), (2, 3), (-1, 2), (2, -1)] {
            let frame = frame_of(&region, w, h);
            for y in -5..15 {
                for x in -6..17 {
                    let edge = (-h..=h).any(|dy| (-w..=w).any(|dx| !region.contains(x + dx, y + dy)));
                    assert_eq!(frame.contains(x, y), region.contains(x, y) && edge, "{w} {h} ({x}, {y})");
                }
            }
        }
        assert_eq!(frame_of(&Region::default(), 1, 1), Region::default());
    }
}
