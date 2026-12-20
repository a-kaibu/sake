//! gdi32 のアルファとキーの転送 (GdiAlphaBlend・GdiTransparentBlt)。画素を直接読み書きする。

use sake_cpu::integer::low_u8;

use super::api::{dc_ref_of, read_guest, write_guest};
use super::surface::{Depth, Layout};
use super::{Bitmap, DcState, Dib, Hgdi, Surface};
use crate::end::End;
use crate::win::api::{At, FALSE, TRUE, unsupported};
use crate::win::error::WinError;
use crate::win::state;

use crate::win::{Env, Reply, Windows};

/// 1 つの画素の 4 つの道を、割合 127/255 の丸めで混ぜる `(a*x + 127) / 255`。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: `(x*scale + 127) / 255` の整数の商
fn scale255(x: u32, scale: u32) -> Option<u32> {
    u32::try_from((u64::from(x).checked_mul(u64::from(scale))?.checked_add(127)?).checked_div(255)?).ok()
}

/// GDI の AlphaBlend (msimg32 の AlphaBlend が呼ぶ gdi32 のもの): 転送元の画素をアルファで転送先に混ぜる。
///
/// 実機で測った規則:
/// - 転送元と転送先はどちらも 32 ビットの DIB の面に限る (それ以外は測っていない)。
/// - 幅か高さが負なら FALSE、0 なら何もせず TRUE。大きさが違っても転写し、範囲の外でも TRUE。
/// - フラグ無し (定数だけ): 4 つの道のどれも `(s*c + d*(255-c) + 127) / 255`。はみ出ない。
/// - AC_SRC_ALPHA: 転送元をまず定数で `(x*c + 127) / 255` に縮めてから、道ごとに
///   `(sp + (d*(255-sa) + 127) / 255) % 256` (はみ出ると回り込む)。縮めたアルファが 0 の画素は転送先のまま。
///   アルファの道も同じ形で、`sp` に縮めたアルファを使う。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドル、DIB でない面、32 ビットでない面、範囲を読み書きできなければ `End`
/// - 後: 混ぜたら TRUE。幅か高さが負なら FALSE、0 なら何もせず TRUE
/// - 変える: env
/// - 失敗: 変えうる env — 画素を読み書きするために借りる。書く途中で止まる
pub(crate) fn gdi_alpha_blend(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 11]) -> Result<Reply, End> {
    const API: &str = "GdiAlphaBlend";
    let [dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, blend] = args;
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で FALSE とする (membad プローブの alphablend.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    }
    // 実機で測った検証の規則 (abprobe2): 大きさに 0 があれば空で TRUE、なければ負は FALSE。
    // 転送元の矩形は転送元のビットマップに全部入ること。転送先の位置は検査しない。
    if width == 0 || height == 0 || swidth == 0 || sheight == 0 {
        return Ok(Reply::Return(TRUE));
    }
    if width.cast_signed() < 0 || height.cast_signed() < 0 || swidth.cast_signed() < 0 || sheight.cast_signed() < 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = dib_for_blend(win, API, dc_ref_of(win, API, dc)?)?;
    let source = dib_for_blend(win, API, dc_ref_of(win, API, source_dc)?)?;
    let constant = (blend >> 16) & 0xFF;
    let perpixel = blend >> 24 & 1 == 1;
    // 定数 255 でフラグ無しなら写しと同じで、アルファの道の無い転送元の画素はアルファ 0 になる
    // (alpha-palette-1-255: 1 ビットの転送元で出力のアルファは 0。254 以下の混ぜる計算では 255 扱い)。
    let flat_alpha = constant == 255 && !perpixel && source.layout.depth() != Depth::Rgb32;
    // AC_SRC_ALPHA は 32 ビットの転送元に限る — 他の形式では FALSE (abprobe1)。
    if perpixel && source.layout.depth() != Depth::Rgb32 {
        return Ok(Reply::Return(FALSE));
    }
    // 転送元の矩形が転送元の面から出れば FALSE。
    if sx.cast_signed() < 0 || sy.cast_signed() < 0
        || i64::from(sx.cast_signed()).wrapping_add(i64::from(swidth.cast_signed())) > i64::from(source.layout.width())
        || i64::from(sy.cast_signed()).wrapping_add(i64::from(sheight.cast_signed())) > i64::from(source.layout.height())
    {
        return Ok(Reply::Return(FALSE));
    }
    // 転送先の矩形のうち面の内側だけを塗る。転送元の外は 0 とみなす。
    let dx0 = i64::from(x.cast_signed());
    let dy0 = i64::from(y.cast_signed());
    let width = i64::from(width);
    let height = i64::from(height);
    let swidth = i64::from(swidth);
    let sheight = i64::from(sheight);
    let area = BlendArea { x: dx0, y: dy0, width, height, sx: i64::from(sx.cast_signed()), sy: i64::from(sy.cast_signed()), swidth, sheight };
    let spots = blend_spots(&target.layout, &area)?;
    for (device_x, device_y, src_x, src_y) in spots {
            let (scolor, sa0) = read_color(win, env, &source, src_x, src_y)?.unwrap_or((super::Rgb { red: 0, green: 0, blue: 0 }, 0));
            let (dcolor, da) = read_color(win, env, &target, device_x, device_y)?.unwrap_or((super::Rgb { red: 0, green: 0, blue: 0 }, 0));
            let [sb, sg, sr] = [scolor.blue, scolor.green, scolor.red];
            let [db, dg, dr] = [dcolor.blue, dcolor.green, dcolor.red];
            let (ob, og, ored, oa) = if perpixel {
                // 転送元を定数で縮めてから、ピクセル毎のアルファで混ぜる。
                let scale_ch = |v: u8| -> Result<u8, End> {
                    u8::try_from(scale255(u32::from(v), constant).ok_or(state("画素の道"))? & 0xFF).map_err(|_| state("画素の道"))
                };
                let (sb, sg, sr, sa) = (scale_ch(sb)?, scale_ch(sg)?, scale_ch(sr)?, scale_ch(sa0)?);
                if sa == 0 {
                    continue;
                }
                let complement = 255u32.checked_sub(u32::from(sa)).ok_or(state("アルファの補"))?;
                let blend_ch = |sc: u8, dch: u8| -> Result<u8, End> {
                    let mixed = u32::from(sc).checked_add(scale255(u32::from(dch), complement).ok_or(state("画素の道"))?).ok_or(state("合成の和"))?;
                    u8::try_from(mixed & 0xFF).map_err(|_| state("画素の道"))
                };
                (blend_ch(sb, db)?, blend_ch(sg, dg)?, blend_ch(sr, dr)?, blend_ch(sa, da)?)
            } else {
                let complement = 255u32.checked_sub(constant).ok_or(state("定数の補"))?;
                let blend_ch = |sc: u8, dch: u8| -> Result<u8, End> {
                    let weighted = u32::from(sc).checked_mul(constant).ok_or(state("合成の積"))?;
                    let mixed = u32::from(dch).checked_mul(complement).and_then(|v| v.checked_add(weighted)).and_then(|v| v.checked_add(127)).and_then(|v| v.checked_div(255)).ok_or(state("合成の商"))?;
                    u8::try_from(mixed & 0xFF).map_err(|_| state("画素の道"))
                };
                (blend_ch(sb, db)?, blend_ch(sg, dg)?, blend_ch(sr, dr)?, blend_ch(sa0, da)?)
            };
            let oa = if flat_alpha { 0 } else { oa };
            write_color(win, env, &target, device_x, device_y, super::Rgb { red: ored, green: og, blue: ob }, oa)?;
    }
    Ok(Reply::Return(TRUE))
}

/// ブレンドの転送の形: 転送先の矩形と転送元の矩形。
struct BlendArea {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    sx: i64,
    sy: i64,
    swidth: i64,
    sheight: i64,
}

/// ブレンドの転送の画素の並び: 転送先の矩形のうち面の内側の画素ごとに、
/// 転送先の装置の位置と、整数の最近傍で写す転送元の装置の位置。
///
/// # 契約
/// - 前: なし
/// - 拒む: 位置の計算が桁あふれすれば `End`
/// - 後: 転送先の画素の行優先の並びで、(転送先の x、転送先の y、転送元の x、転送元の y)。面の外の画素は無い
fn blend_spots(layout: &Layout, area: &BlendArea) -> Result<Vec<(i64, i64, i64, i64)>, End> {
    let tw = i64::from(layout.width());
    let th = i64::from(layout.height());
    let mut spots = Vec::new();
    for row in 0..area.height {
        for col in 0..area.width {
            let device_x = area.x.checked_add(col).ok_or(state("転送先の位置"))?;
            let device_y = area.y.checked_add(row).ok_or(state("転送先の位置"))?;
            if device_x < 0 || device_x >= tw || device_y < 0 || device_y >= th {
                continue;
            }
            // 転送元の画素: 大きさが違うときは転送先の画素の真ん中にいちばん近い画素
            // (実機で測った規則: (2×先+1)×元÷(2×先の数) の切り捨て — guest/gditrans.golden の shrink・grow35)。
            let src_x = area.sx.checked_add(
                col.checked_mul(2).and_then(|v| v.checked_add(1)).and_then(|v| v.checked_mul(area.swidth)).and_then(|v| v.checked_div(area.width.checked_mul(2)?)).ok_or(state("転送元の位置"))?,
            ).ok_or(state("転送元の位置"))?;
            let src_y = area.sy.checked_add(
                row.checked_mul(2).and_then(|v| v.checked_add(1)).and_then(|v| v.checked_mul(area.sheight)).and_then(|v| v.checked_div(area.height.checked_mul(2)?)).ok_or(state("転送元の位置"))?,
            ).ok_or(state("転送元の位置"))?;
            spots.push((device_x, device_y, src_x, src_y));
        }
    }
    Ok(spots)
}

/// DIB の画素の色とアルファを読む。面の外は `None`。アルファは 32 ビットだけが持ち、他は 255。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ `End`
/// - 後: 画素の色とアルファ。形式の変換は色表への最も近い色ではなく生の値からの復元
/// - 変える: env
/// - 失敗: 変えうる env — 画素を読むために借りる
fn read_color(win: &Windows, env: &mut Env<'_>, dib: &Dib, col: i64, row: i64) -> Result<Option<(super::Rgb, u8)>, End> {
    let width = i64::from(dib.layout.width());
    if col < 0 || col >= width {
        return Ok(None);
    }
    let Some(mem_row) = memory_row_of(&dib.layout, row) else { return Ok(None) };
    let stride = usize::try_from(dib.layout.stride()).map_err(|_| state("行の幅"))?;
    let row_addr = usize::try_from(dib.bits.get()).ok().and_then(|bits| usize::try_from(mem_row).ok()?.checked_mul(stride)?.checked_add(bits)).ok_or(state("行の位置"))?;
    let row_bytes = read_guest(win, env, u32::try_from(row_addr).map_err(|_| state("行のアドレス"))?, stride)?.ok_or(state("行の読み取り"))?;
    let depth = dib.layout.depth();
    let x = u32::try_from(col).map_err(|_| state("画素の列"))?;
    let raw = super::dibcopy::row_pixel(&row_bytes, x, depth).ok_or(state("画素の値"))?;
    let color = super::surface::from_raw(raw, depth, &dib.palette);
    let alpha = if depth == super::surface::Depth::Rgb32 { low_u8(raw >> 24) } else { 255 };
    Ok(Some((color, alpha)))
}

/// DIB の画素に色とアルファを転送先の形式で書く。番号の形式は最も近い色の番号。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読み書きできなければ `End`
/// - 後: 画素に色を書く。32 ビットはアルファも書き、他は色だけ
/// - 変える: env
/// - 失敗: 変えうる env
fn write_color(win: &Windows, env: &mut Env<'_>, dib: &Dib, col: i64, row: i64, color: super::Rgb, alpha: u8) -> Result<(), End> {
    let Some(mem_row) = memory_row_of(&dib.layout, row) else { return Ok(()) };
    let stride = usize::try_from(dib.layout.stride()).map_err(|_| state("行の幅"))?;
    let row_offset = usize::try_from(mem_row).ok().and_then(|row| row.checked_mul(stride)).ok_or(state("行の位置"))?;
    let row_addr = usize::try_from(dib.bits.get()).ok().and_then(|bits| bits.checked_add(row_offset)).ok_or(state("行の位置"))?;
    let row_va = u32::try_from(row_addr).map_err(|_| state("行のアドレス"))?;
    let row_bytes = read_guest(win, env, row_va, stride)?.ok_or(state("行の読み取り"))?;
    let depth = dib.layout.depth();
    let mut row_mut = row_bytes.to_vec();
    let x = u32::try_from(col).map_err(|_| state("画素の列"))?;
    let mut raw = super::surface::to_raw_nearest(color, depth, &dib.palette).ok_or(state("画素の値"))?;
    if depth == super::surface::Depth::Rgb32 {
        raw |= u32::from(alpha) << 24;
    }
    super::dibcopy::row_pixel_put(&mut row_mut, x, depth, raw);
    write_guest(win, env, row_va, &row_mut)?;
    Ok(())
}

/// アルファ系の転送で、DC のハンドルから 32 ビットか 24 ビットの DIB を取る。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドル、ビットマップでない面、DIB でないビットマップなら `End`
/// - 後: その DC が選んでいるビットマップの DIB の写し
fn dib_for_blend(win: &Windows, api: &'static str, dc: &DcState) -> Result<Dib, End> {
    let Surface::Bitmap(handle) = dc.surface else { return Err(unsupported(api, "ビットマップでない面")) };
    let Some(Bitmap::Dib(dib)) = win.gdi.bitmap(handle) else { return Err(unsupported(api, "DIB でないビットマップ")) };
    Ok(dib.clone())
}

/// 装置の行番号を DIB メモリの行番号にする (下から上なら裏返す)。面の外は `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 装置の行が面の内側ならメモリの行、外なら `None`
fn memory_row_of(layout: &Layout, row: i64) -> Option<i64> {
    let height = i64::from(layout.height());
    if row < 0 || row >= height {
        return None;
    }
    if layout.top_down() { Some(row) } else { height.checked_sub(1).and_then(|height| height.checked_sub(row)) }
}

/// DIB メモリの中の画素の位置 (行・列からのオフセット)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: メモリの行 `mem_row`・列 `col`・1 画素 `pixel_bytes` バイトの画素の、行の先頭からのバイト数
fn pixel_offset(mem_row: i64, stride: usize, col: i64, pixel_bytes: usize) -> Option<usize> {
    usize::try_from(mem_row).ok()?.checked_mul(stride)?.checked_add(usize::try_from(col).ok()?.checked_mul(pixel_bytes)?)
}

/// GDI の TransparentBlt (msimg32 のものが呼ぶ gdi32 のもの): キーの色に一致しない画素だけを写す。
///
/// 実機で測った規則:
/// - 転送元の画素の RGB (アルファは見ない) がキーの COLORREF と一致する画素は写さない (転送先のまま)。
/// - 写す画素は RGB をそのまま写し、32 ビットの転送先のアルファは 0 にする。
/// - 幅か高さが 0 か負なら FALSE (AlphaBlend と違って 0 でも FALSE)。縮小・拡大・範囲の外は TRUE。
/// - DC が NULL なら FALSE。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドル、ビットマップでない面、DIB でないビットマップ、測っていない深さの面なら `End`
/// - 後: 写したら TRUE。幅か高さが 0 か負、DC が NULL なら FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 画素を読み書きするために借りる。書く途中で止まる
pub(crate) fn gdi_transparent_blt(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 11]) -> Result<Reply, End> {
    const API: &str = "GdiTransparentBlt";
    let [dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, key] = args;
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で FALSE とする (membad プローブの transpblt.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    }
    // 実機で測った検証 (tbprobe1): 大きさは 0 でも負でも FALSE。転送元の矩形は面に全部入ること。
    // 転送先の位置は検査しない。
    if width.cast_signed() <= 0 || height.cast_signed() <= 0 || swidth.cast_signed() <= 0 || sheight.cast_signed() <= 0 {
        return Ok(Reply::Return(FALSE));
    }
    if dc == 0 || source_dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = dib_for_blend(win, API, dc_ref_of(win, API, dc)?)?;
    let source = dib_for_blend(win, API, dc_ref_of(win, API, source_dc)?)?;
    if sx.cast_signed() < 0 || sy.cast_signed() < 0
        || i64::from(sx.cast_signed()).wrapping_add(i64::from(swidth.cast_signed())) > i64::from(source.layout.width())
        || i64::from(sy.cast_signed()).wrapping_add(i64::from(sheight.cast_signed())) > i64::from(source.layout.height())
    {
        return Ok(Reply::Return(FALSE));
    }
    let kr = key & 0xFF;
    let kg = key >> 8 & 0xFF;
    let kb = key >> 16 & 0xFF;
    let dx0 = i64::from(x.cast_signed());
    let dy0 = i64::from(y.cast_signed());
    let width = i64::from(width);
    let height = i64::from(height);
    let swidth = i64::from(swidth);
    let sheight = i64::from(sheight);
    let area = BlendArea { x: dx0, y: dy0, width, height, sx: i64::from(sx.cast_signed()), sy: i64::from(sy.cast_signed()), swidth, sheight };
    let spots = blend_spots(&target.layout, &area)?;
    for (device_x, device_y, src_x, src_y) in spots {
        // 転送元の画素を読む。面の外はキーに一致しないとして RGB 0 とみなす。
        let (scolor, _) = read_color(win, env, &source, src_x, src_y)?.unwrap_or((super::Rgb { red: 0, green: 0, blue: 0 }, 0));
        // キーに一致する画素は写さない。
        if u32::from(scolor.blue) == kb && u32::from(scolor.green) == kg && u32::from(scolor.red) == kr {
            continue;
        }
        write_color(win, env, &target, device_x, device_y, scolor, 0)?;
    }
    Ok(Reply::Return(TRUE))
}
