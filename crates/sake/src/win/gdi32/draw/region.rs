//! FillRgn・PaintRgn・InvertRgn・FrameRgn の描画先と領域の扱い。

use super::{Area, At, DcState, End, Env, Hgdi, PATCOPY, Region, Reply, Target, Windows, fill, paint, pattern, selected_brush, state, draw_target, unsupported};

/// # 契約
/// - 前: なし
/// - 拒む: DC か領域でないハンドル、描画先を用意できなければ `End`
/// - 後: どちらかが NULL なら None。それ以外は描画先と論理座標の領域を返す
fn region_target<'a>(win: &'a Windows, api: &'static str, dc: u32, rgn: u32) -> Result<Option<(Target, &'a Region)>, End> {
    if dc == 0 || rgn == 0 {
        return Ok(None);
    }
    let target = draw_target(win, api, dc)?;
    let region = win.gdi32.region(Hgdi(rgn)).ok_or(unsupported(api, "領域でないハンドル"))?;
    Ok(Some((target, region)))
}

/// # 契約
/// - 前: なし
/// - 拒む: i32 の範囲に丸めた座標を変換できなければ `End`
/// - 後: DC が受け取る i32 の範囲に収めた論理座標
fn logical_coord(value: i64) -> Result<i32, End> {
    i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).map_err(|_| state("領域の座標"))
}

/// 描き始める前に領域の全矩形を装置座標に変換する。
///
/// # 契約
/// - 前: なし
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
/// - 前: なし
/// - 拒む: 無効な DC・領域・ブラシ、`fill` の拒むものは `End`
/// - 後: 指定したブラシ、指定がなければ選択中のブラシで領域を PATCOPY して 1。DC か領域が NULL なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — `fill` に従う
fn fill_region(win: &mut Windows, env: &mut Env<'_>, api: &'static str, dc: u32, rgn: u32, brush: Option<Hgdi>) -> Result<Reply, End> {
    let Some((target, region)) = region_target(win, api, dc, rgn)? else {
        return Ok(Reply::Return(0));
    };
    let brush = match brush {
        Some(handle) => win.gdi32.brush(handle).ok_or(unsupported(api, "ブラシでないハンドル"))?,
        None => selected_brush(win, &target.dc)?,
    };
    for area in region_device_areas(&target.dc, region)? {
        fill(win, env, api, &target, area, brush, PATCOPY)?;
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、領域でないかブラシでないハンドル、`fill` の拒むものは `End`
/// - 後: 領域の矩形を論理の座標から装置の座標にし、ブラシで PATCOPY して 1。NULL なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — `fill` に従う
pub(in crate::win::gdi32) fn fill_rgn(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, rgn, brush]: [u32; 3]) -> Result<Reply, End> {
    fill_region(win, env, "FillRgn", dc, rgn, Some(Hgdi(brush)))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、領域でないハンドル、`fill` の拒むものは `End`
/// - 後: 領域を DC の選んであるブラシで PATCOPY して 1。NULL なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — `fill` に従う
pub(in crate::win::gdi32) fn paint_rgn(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, rgn]: [u32; 2]) -> Result<Reply, End> {
    fill_region(win, env, "PaintRgn", dc, rgn, None)
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、領域でないハンドル、帯を読み書きできなければ `End`
/// - 後: 領域の画素を反転して 1。NULL なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読み書きの途中で止まる
pub(in crate::win::gdi32) fn invert_rgn(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, rgn]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "InvertRgn";
    let Some((target, region)) = region_target(win, API, dc, rgn)? else {
        return Ok(Reply::Return(0));
    };
    for device_area in region_device_areas(&target.dc, region)? {
        for &part in target.clip.intersect(device_area).areas() {
            paint(win, env, &target.pixels, part, |_, _, old| Ok(!old))?;
        }
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、領域でないかブラシでないハンドル、帯を読み書きできなければ `End`
/// - 後: 領域の縁をブラシで塗って 1。縁は領域の画素で、左右 w・上下 h 以内の近傍に領域の外があるもの (guest/gdirgn2.golden)。NULL なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読み書きの途中で止まる
pub(in crate::win::gdi32) fn frame_rgn(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, rgn, brush, w, h]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "FrameRgn";
    let Some((target, region)) = region_target(win, API, dc, rgn)? else {
        return Ok(Reply::Return(0));
    };
    let brush = win.gdi32.brush(Hgdi(brush)).ok_or(unsupported(API, "ブラシでないハンドル"))?;
    let (w, h) = (i64::from(w.cast_signed()), i64::from(h.cast_signed()));
    // 縁の判定は領域の座標 (論理) で行い、塗りは装置の座標に直す。原点のずらしだけなので形は変わらない。
    let pat = pattern(API, brush, &target.pixels, &target.dc.attributes)?;
    let Some(bounds) = region.bounds() else { return Ok(Reply::Return(1)) };
    // 描画中も隣の画素が領域内かを調べるため、ここだけ論理座標の領域を保持する。
    let region = region.clone();
    let mut y = bounds.top;
    while y < bounds.bottom {
        let mut x = bounds.left;
        while x < bounds.right {
            if region.contains(x, y) {
                let mut edge = false;
                let mut dy = h.saturating_neg();
                'outer: while dy <= h {
                    let mut dx = w.saturating_neg();
                    while dx <= w {
                        if (dx != 0 || dy != 0) && !region.contains(x.saturating_add(dx), y.saturating_add(dy)) {
                            edge = true;
                            break 'outer;
                        }
                        dx = dx.saturating_add(1);
                    }
                    dy = dy.saturating_add(1);
                }
                if edge {
                    let (px, py) = target.dc.device(logical_coord(x)?, logical_coord(y)?);
                    if target.clip.contains(px, py) {
                        let cell = Area { left: px, top: py, right: px.saturating_add(1), bottom: py.saturating_add(1) };
                        paint(win, env, &target.pixels, cell, |px_, py_, _| Ok(pat.at(px_, py_)))?;
                    }
                }
            }
            x = x.saturating_add(1);
        }
        y = y.saturating_add(1);
    }
    Ok(Reply::Return(1))
}
