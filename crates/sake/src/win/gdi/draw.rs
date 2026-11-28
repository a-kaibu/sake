//! 描画の関数: PatBlt・BitBlt・SetPixel・GetPixel・FillRect、原点、clip、GdiFlush。
//!
//! 描く範囲は装置の座標で、面の全体と clip の矩形の重なりへ切る。画素は DIB のメモリの行の帯を
//! 読み、書き換えて書き戻す (ゲストが直に書いた内容も、そのまま次の描画が見る)。

use super::api::{dc_of, read_guest, write_guest};
use super::surface::{Area, Band, Depth, Rgb, from_raw, rop3, to_raw, uses_pattern, uses_source};
use super::{Brush, Dc, Dib, Hgdi};
use crate::end::End;
use crate::guest::host_len;
use crate::win::api::{At, TRUE, unsupported};
use crate::win::{Env, Reply, Windows, state};

/// CLR_INVALID。
const CLR_INVALID: u32 = 0xFFFF_FFFF;
/// NULLREGION・SIMPLEREGION・COMPLEXREGION。
const NULLREGION: u32 = 1;
const SIMPLEREGION: u32 = 2;
const COMPLEXREGION: u32 = 3;
/// PATCOPY の番号。
const PATCOPY: u8 = 0xF0;
/// FillRect のブラシのうち、システムの色の番号 (COLOR_* + 1) として扱われる値の上限。
const SYSTEM_COLORS: u32 = 0x1F;

/// 描く先: DC の状態、選んでいる DIB、面と clip の重なり。
struct Target {
    dc: Dc,
    dib: Dib,
    clip: Area,
}

/// DC と、その DC が選んでいる DIB。
fn target(win: &Windows, api: &'static str, handle: u32) -> Result<Target, End> {
    let dc = dc_of(win, api, handle)?;
    let dib = win.gdi.dib_of(&dc).ok_or(unsupported(api, "既定の 1 ビットのビットマップへの描画"))?.clone();
    let bounds = dib.layout.bounds();
    let clip = dc.clip.map_or(bounds, |clip| clip.intersect(bounds));
    Ok(Target { dc, dib, clip })
}

/// ROP の値の三項の番号。
fn rop_code(rop: u32) -> u8 {
    let [_, _, code, _] = rop.to_le_bytes();
    code
}

/// 論理の左上と大きさを装置の矩形にする。負の幅・高さは扱わない。
fn area(api: &'static str, dc: &Dc, x: u32, y: u32, width: u32, height: u32) -> Result<Area, End> {
    let (width, height) = (width.cast_signed(), height.cast_signed());
    if width < 0 || height < 0 {
        return Err(unsupported(api, "負の幅か高さ"));
    }
    let (left, top) = dc.device(x.cast_signed(), y.cast_signed());
    Ok(Area::at(left, top, i64::from(width), i64::from(height)))
}

/// ブラシの色の、DIB の形式での生の値。
fn pattern(api: &'static str, brush: Brush, dib: &Dib) -> Result<u32, End> {
    match brush {
        Brush::Solid(color) => to_raw(color, dib.layout.depth(), &dib.palette).ok_or(unsupported(api, "色表が空の DIB")),
        Brush::Hollow => Err(unsupported(api, "中空のブラシで塗る ROP")),
    }
}

/// 矩形 `area` (面の中) を含む行の帯。
fn band_of(dib: &Dib, area: Area) -> Result<Band, End> {
    let row = |value: i64| u32::try_from(value).map_err(|_| state("面の外の行"));
    dib.layout.band(row(area.top)?, row(area.bottom)?).ok_or(state("面の外の行"))
}

/// 帯を読む。
fn read_band(win: &Windows, env: &mut Env<'_>, dib: &Dib, band: Band) -> Result<Vec<u8>, End> {
    let at = dib.bits.get().checked_add(band.offset).ok_or(state("DIB の位置"))?;
    read_guest(win, env, at, host_len(band.len))?.ok_or(state("DIB のメモリを読めない"))
}

/// 面の中の空でない矩形 `area` の各画素を `pixel(x, y, 転送先)` の値にする。
fn paint(win: &Windows, env: &mut Env<'_>, dib: &Dib, area: Area, mut pixel: impl FnMut(u32, u32, u32) -> Result<u32, End>) -> Result<(), End> {
    let band = band_of(dib, area)?;
    let mut bytes = read_band(win, env, dib, band)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    for y in coord(area.top)?..coord(area.bottom)? {
        for x in coord(area.left)?..coord(area.right)? {
            let old = band.get(&bytes, x, y).ok_or(state("帯の外の画素"))?;
            let new = pixel(x, y, old)?;
            band.put(&mut bytes, x, y, new).ok_or(state("帯の外の画素"))?;
        }
    }
    let at = dib.bits.get().checked_add(band.offset).ok_or(state("DIB の位置"))?;
    if write_guest(win, env, at, &bytes)? { Ok(()) } else { Err(state("DIB のメモリへ書けない")) }
}

/// 転送元を使わない ROP で、論理の矩形を塗る。
fn fill(win: &Windows, env: &mut Env<'_>, api: &'static str, target: &Target, area: Area, brush: Brush, code: u8) -> Result<(), End> {
    let clipped = area.intersect(target.clip);
    if clipped.is_empty() {
        return Ok(());
    }
    let pat = if uses_pattern(code) { pattern(api, brush, &target.dib)? } else { 0 };
    paint(win, env, &target.dib, clipped, |_, _, old| Ok(rop3(code, pat, 0, old)))
}

/// DC が選んでいるブラシ。
fn selected_brush(win: &Windows, dc: &Dc) -> Result<Brush, End> {
    win.gdi.brush(dc.brush).ok_or(state("DC のブラシが無い"))
}

pub(super) fn pat_blt(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, x, y, width, height, rop]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "PatBlt";
    let code = rop_code(rop);
    if uses_source(code) {
        return Err(unsupported(API, "転送元を使う ROP"));
    }
    let target = target(win, API, dc)?;
    let area = area(API, &target.dc, x, y, width, height)?;
    fill(win, env, API, &target, area, selected_brush(win, &target.dc)?, code)?;
    Ok(Reply::Return(TRUE))
}

/// 転送元の画素を、転送先の形式の生の値にする。同じ形式 (8 ビットは同じ色表) なら生の値の
/// まま、違えば色を通して変える (8 ビットの転送先は最も近い色の番号)。
fn convert(api: &'static str, raw: u32, from: &Dib, to: &Dib) -> Result<u32, End> {
    let (source, dest) = (from.layout.depth(), to.layout.depth());
    let same_table = source != Depth::Indexed8 || from.palette == to.palette;
    if source == dest && same_table {
        return Ok(raw);
    }
    let color = from_raw(raw, source, &from.palette).ok_or(unsupported(api, "色表の外の番号の画素"))?;
    to_raw(color, dest, &to.palette).ok_or(unsupported(api, "色表が空の DIB"))
}

pub(super) fn bit_blt(win: &mut Windows, env: &mut Env<'_>, _: At, args: [u32; 9]) -> Result<Reply, End> {
    const API: &str = "BitBlt";
    let [dc, x, y, width, height, source_dc, source_x, source_y, rop] = args;
    let code = rop_code(rop);
    let target = target(win, API, dc)?;
    let area = area(API, &target.dc, x, y, width, height)?;
    let brush = selected_brush(win, &target.dc)?;
    if !uses_source(code) {
        fill(win, env, API, &target, area, brush, code)?;
        return Ok(Reply::Return(TRUE));
    }
    let source = target_of_source(win, API, source_dc)?;
    let clipped = area.intersect(target.clip);
    if clipped.is_empty() {
        return Ok(Reply::Return(TRUE));
    }
    let (sx, sy) = source.dc.device(source_x.cast_signed(), source_y.cast_signed());
    let from = clipped.shift(sx.saturating_sub(area.left), sy.saturating_sub(area.top));
    if from.intersect(source.dib.layout.bounds()) != from {
        return Err(unsupported(API, "転送元のビットマップの外を含む転送"));
    }
    // 転送元を先に全て読む (同じ DIB の中で重なる転送も、読んでから書く)。
    let band = band_of(&source.dib, from)?;
    let bytes = read_band(win, env, &source.dib, band)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    let mut pixels = Vec::new();
    for row in coord(from.top)?..coord(from.bottom)? {
        for column in coord(from.left)?..coord(from.right)? {
            let raw = band.get(&bytes, column, row).ok_or(state("帯の外の画素"))?;
            pixels.push(convert(API, raw, &source.dib, &target.dib)?);
        }
    }
    let pat = if uses_pattern(code) { pattern(API, brush, &target.dib)? } else { 0 };
    let mut next = pixels.into_iter();
    paint(win, env, &target.dib, clipped, |_, _, old| Ok(rop3(code, pat, next.next().ok_or(state("転送元の画素の数"))?, old)))?;
    Ok(Reply::Return(TRUE))
}

/// 転送元の DC と DIB。
fn target_of_source(win: &Windows, api: &'static str, handle: u32) -> Result<Target, End> {
    if handle == 0 {
        return Err(unsupported(api, "転送元を使う ROP で転送元の DC が NULL"));
    }
    target(win, api, handle)
}

/// 色を COLORREF から読む。
fn color(api: &'static str, value: u32) -> Result<Rgb, End> {
    Rgb::from_colorref(value).ok_or(unsupported(api, "PALETTEINDEX・PALETTERGB の色"))
}

/// 論理の点の装置の座標。clip の外なら `None`。
fn point(target: &Target, x: u32, y: u32) -> Option<Area> {
    let (x, y) = target.dc.device(x.cast_signed(), y.cast_signed());
    target.clip.contains(x, y).then_some(Area::at(x, y, 1, 1))
}

pub(super) fn set_pixel(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, x, y, value]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "SetPixel";
    let target = target(win, API, dc)?;
    let wanted = color(API, value)?;
    let Some(at) = point(&target, x, y) else { return Ok(Reply::Return(CLR_INVALID)) };
    let (depth, palette) = (target.dib.layout.depth(), &target.dib.palette);
    let raw = to_raw(wanted, depth, palette).ok_or(unsupported(API, "色表が空の DIB"))?;
    paint(win, env, &target.dib, at, |_, _, _| Ok(raw))?;
    // 返すのは書いた画素の色 (形式で表せる色へ丸めた後)。
    let written = from_raw(raw, depth, palette).ok_or(state("書いた画素の色"))?;
    Ok(Reply::Return(written.colorref()))
}

pub(super) fn get_pixel(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, x, y]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetPixel";
    let target = target(win, API, dc)?;
    let Some(at) = point(&target, x, y) else { return Ok(Reply::Return(CLR_INVALID)) };
    let band = band_of(&target.dib, at)?;
    let bytes = read_band(win, env, &target.dib, band)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    let raw = band.get(&bytes, coord(at.left)?, coord(at.top)?).ok_or(state("帯の外の画素"))?;
    let found = from_raw(raw, target.dib.layout.depth(), &target.dib.palette).ok_or(unsupported(API, "色表の外の番号の画素"))?;
    Ok(Reply::Return(found.colorref()))
}

/// 原点の種類。
#[derive(Clone, Copy, Debug)]
enum Origin {
    Viewport,
    Window,
}

fn set_origin(win: &mut Windows, env: &mut Env<'_>, api: &'static str, which: Origin, [dc, x, y, old]: [u32; 4]) -> Result<Reply, End> {
    let current = dc_of(win, api, dc)?;
    let previous = match which {
        Origin::Viewport => current.viewport,
        Origin::Window => current.window,
    };
    if old != 0 {
        let bytes: Vec<u8> = [previous.0, previous.1].iter().flat_map(|value| value.to_le_bytes()).collect();
        if !write_guest(win, env, old, &bytes)? {
            return Err(unsupported(api, "書けない POINT"));
        }
    }
    let slot = win.gdi.dc_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    let value = (x.cast_signed(), y.cast_signed());
    match which {
        Origin::Viewport => slot.viewport = value,
        Origin::Window => slot.window = value,
    }
    Ok(Reply::Return(TRUE))
}

pub(super) fn set_viewport_org_ex(win: &mut Windows, env: &mut Env<'_>, _: At, args: [u32; 4]) -> Result<Reply, End> {
    set_origin(win, env, "SetViewportOrgEx", Origin::Viewport, args)
}

pub(super) fn set_window_org_ex(win: &mut Windows, env: &mut Env<'_>, _: At, args: [u32; 4]) -> Result<Reply, End> {
    set_origin(win, env, "SetWindowOrgEx", Origin::Window, args)
}

pub(super) fn intersect_clip_rect(win: &mut Windows, _: &mut Env<'_>, _: At, [dc, left, top, right, bottom]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "IntersectClipRect";
    let current = dc_of(win, API, dc)?;
    let [left, top, right, bottom] = [left, top, right, bottom].map(u32::cast_signed);
    if right < left || bottom < top {
        return Err(unsupported(API, "左と右か上と下が逆の矩形"));
    }
    let (x0, y0) = current.device(left, top);
    let (x1, y1) = current.device(right, bottom);
    let rect = Area { left: x0, top: y0, right: x1, bottom: y1 };
    let clip = current.clip.map_or(rect, |clip| clip.intersect(rect));
    let bounds = win.gdi.dib_of(&current).map(|dib| dib.layout.bounds()).ok_or(unsupported(API, "既定の 1 ビットのビットマップの DC"))?;
    win.gdi.dc_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.clip = Some(clip);
    // 空でない clip は、面の中の一つの矩形でも COMPLEXREGION を返す (Windows 実機、
    // guest/gdi.golden の clip.intersect)。
    Ok(Reply::Return(if clip.intersect(bounds).is_empty() { NULLREGION } else { COMPLEXREGION }))
}

pub(super) fn select_clip_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [dc, region]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "SelectClipRgn";
    dc_of(win, API, dc)?;
    if region != 0 {
        return Err(unsupported(API, "領域の指定"));
    }
    win.gdi.dc_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.clip = None;
    Ok(Reply::Return(SIMPLEREGION))
}

pub(super) fn gdi_flush(_: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    // 描画は関数の中で DIB のメモリへ書き終えているので、待つものは無い。
    Ok(Reply::Return(TRUE))
}

/// user32 の FillRect: 選んでいないブラシで論理の矩形を塗る (PATCOPY)。
pub(crate) fn fill_rect(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, rect, brush]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "FillRect";
    let target = target(win, API, dc)?;
    if brush <= SYSTEM_COLORS {
        return Err(unsupported(API, "システムの色の番号のブラシ"));
    }
    let brush = win.gdi.brush(Hgdi(brush)).ok_or(unsupported(API, "ブラシでないハンドル"))?;
    let bytes = read_guest(win, env, rect, 16)?.ok_or(unsupported(API, "読めない RECT"))?;
    let word = |at: usize| bytes.get(at..at.saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, i32::from_le_bytes);
    let [left, top, right, bottom] = [word(0), word(4), word(8), word(12)];
    if right < left || bottom < top {
        return Err(unsupported(API, "左と右か上と下が逆の矩形"));
    }
    let (x0, y0) = target.dc.device(left, top);
    let (x1, y1) = target.dc.device(right, bottom);
    fill(win, env, API, &target, Area { left: x0, top: y0, right: x1, bottom: y1 }, brush, PATCOPY)?;
    Ok(Reply::Return(1))
}
