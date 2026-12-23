//! gdi32 のアルファとキーの転送 (GdiAlphaBlend・GdiTransparentBlt)。画素を直接読み書きする。

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use super::api::dc_ref_of;
use super::surface::{Depth, Layout};
use super::{Bitmap, DcState, Dib, Surface};
use crate::end::End;
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::state;

use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// 1 つの画素の 4 つの道を、割合 127/255 の丸めで混ぜる `(a*x + 127) / 255`。
///
/// # 契約
/// - 拒む: なし
/// - 後: `(x*scale + 127) / 255` の整数の商
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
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
/// - 拒む: DC でないハンドル、DIB でない面、32 ビットでない面、範囲を読み書きできなければ `End`
/// - 後: 混ぜたら TRUE。幅か高さが負なら FALSE、0 なら何もせず TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(crate) fn gdi_alpha_blend(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, blend): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GdiAlphaBlend";
    if width.cast_signed() < 0 || height.cast_signed() < 0 {
        return Ok(Reply::Return(FALSE));
    }
    if width == 0 || height == 0 {
        return Ok(Reply::Return(TRUE));
    }
    let target = dib_for_blend(ctx, API, dc_ref_of(ctx.dll(), API, dc)?)?;
    let source = dib_for_blend(ctx, API, dc_ref_of(ctx.dll(), API, source_dc)?)?;
    if target.layout.depth() != Depth::Rgb32 || source.layout.depth() != Depth::Rgb32 {
        return Err(unsupported(API, Gdi32Case::SurfaceNot32));
    }
    let constant = (blend >> 16) & 0xFF;
    let perpixel = blend >> 24 & 1 == 1;
    let row_bytes = |layout: &Layout| usize::try_from(layout.stride()).map_err(|_| state("行の幅"));
    // 転送先の矩形のうち面の内側だけを塗る。転送元の外は 0 とみなす。
    let dx0 = i64::from(x.cast_signed());
    let dy0 = i64::from(y.cast_signed());
    let stride_t = row_bytes(&target.layout)?;
    let stride_s = row_bytes(&source.layout)?;
    let sw = i64::from(source.layout.width());
    let _sh = i64::from(source.layout.height());
    let read_pixel = |ctx: &mut Ctx<'_, '_, Gdi>, dib: &Dib, stride: usize, row: i64, col: i64, width: i64| -> Result<[u8; 4], End> {
        if col < 0 || col >= width {
            return Ok([0; 4]);
        }
        let Some(mem_row) = memory_row_of(&dib.layout, row) else { return Ok([0; 4]) };
        let offset = pixel_offset(mem_row, stride, col, 4).ok_or(state("画素の位置"))?;
        let addr = usize::try_from(dib.bits.get()).ok().and_then(|bits| bits.checked_add(offset)).ok_or(state("画素のアドレス"))?;
        let mut pixel = [0u8; 4];
        let read = abi::read_vec(ctx.core().process, ctx.env(), Va::new(u32::try_from(addr).map_err(|_| state("画素のアドレス"))?), 4).or_none()?;
        if let Some(bytes) = read {
            pixel.copy_from_slice(&bytes);
        }
        Ok(pixel)
    };
    let width = i64::from(width);
    let height = i64::from(height);
    let swidth = i64::from(swidth);
    let sheight = i64::from(sheight);
    let area = BlendArea { x: dx0, y: dy0, width, height, sx: i64::from(sx.cast_signed()), sy: i64::from(sy.cast_signed()), swidth, sheight };
    let spots = blend_spots(&target.layout, target.bits.get(), stride_t, &area)?;
    for (addr, src_x, src_y) in spots {
            let spx = read_pixel(ctx, &source, stride_s, src_y, src_x, sw)?;
            let mut dpx = [0u8; 4];
            if let Some(bytes) = abi::read_vec(ctx.core().process, ctx.env(), Va::new(addr), 4).or_none()? {
                dpx.copy_from_slice(&bytes);
            }
            let [sb, sg, sr, sa0] = spx;
            let [db, dg, dr, da] = dpx;
            let out = if perpixel {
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
                [blend_ch(sb, db)?, blend_ch(sg, dg)?, blend_ch(sr, dr)?, blend_ch(sa, da)?]
            } else {
                let complement = 255u32.checked_sub(constant).ok_or(state("定数の補"))?;
                let blend_ch = |sc: u8, dch: u8| -> Result<u8, End> {
                    let weighted = u32::from(sc).checked_mul(constant).ok_or(state("合成の積"))?;
                    let mixed = u32::from(dch).checked_mul(complement).and_then(|v| v.checked_add(weighted)).and_then(|v| v.checked_add(127)).and_then(|v| v.checked_div(255)).ok_or(state("合成の商"))?;
                    u8::try_from(mixed & 0xFF).map_err(|_| state("画素の道"))
                };
                [blend_ch(sb, db)?, blend_ch(sg, dg)?, blend_ch(sr, dr)?, blend_ch(sa0, da)?]
            };
            abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &out).or_unsupported(API, Gdi32Case::UnwritablePixelMemory)?;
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
/// 書くアドレスと、整数の最近傍で写す転送元の装置の位置。
///
/// # 契約
/// - 拒む: 位置の計算が桁あふれすれば `End`
/// - 後: 転送先の画素の行優先の並びで、(書くアドレス、転送元の x、転送元の y)。面の外の画素は無い
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Layout, u32, usize, &BlendArea) -> Result<Vec<(u32, i64, i64)>, End>)]
fn blend_spots(layout: &Layout, bits: u32, stride: usize, area: &BlendArea) -> Result<Vec<(u32, i64, i64)>, End> {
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
            let Some(mem_row) = memory_row_of(layout, device_y) else { continue };
            let Some(offset) = pixel_offset(mem_row, stride, device_x, 4) else { continue };
            let Some(addr) = usize::try_from(bits).ok().and_then(|bits| bits.checked_add(offset)).and_then(|addr| u32::try_from(addr).ok()) else { continue };
            spots.push((addr, src_x, src_y));
        }
    }
    Ok(spots)
}

/// アルファ系の転送で、DC のハンドルから 32 ビットか 24 ビットの DIB を取る。
///
/// # 契約
/// - 拒む: DC でないハンドル、ビットマップでない面、DIB でないビットマップなら `End`
/// - 後: その DC が選んでいるビットマップの DIB の写し
fn dib_for_blend(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: &DcState) -> Result<Dib, End> {
    let Surface::Bitmap(handle) = dc.surface else { return Err(unsupported(api, Gdi32Case::SurfaceNotBitmap)) };
    let Some(Bitmap::Dib(dib)) = ctx.dll().bitmap(handle) else { return Err(unsupported(api, Gdi32Case::NotDibBitmap)) };
    Ok(dib.clone())
}

/// 装置の行番号を DIB メモリの行番号にする (下から上なら裏返す)。面の外は `None`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 装置の行が面の内側ならメモリの行、外なら `None`
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Layout, i64) -> Option<i64>)]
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
/// - 拒む: なし
/// - 後: メモリの行 `mem_row`・列 `col`・1 画素 `pixel_bytes` バイトの画素の、行の先頭からのバイト数
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, usize, i64, usize) -> Option<usize>)]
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
/// - 拒む: DC でないハンドル、ビットマップでない面、DIB でないビットマップ、測っていない深さの面なら `End`
/// - 後: 写したら TRUE。幅か高さが 0 か負、DC が NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(crate) fn gdi_transparent_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, key): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GdiTransparentBlt";
    if width.cast_signed() <= 0 || height.cast_signed() <= 0 {
        return Ok(Reply::Return(FALSE));
    }
    if dc == 0 || source_dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = dib_for_blend(ctx, API, dc_ref_of(ctx.dll(), API, dc)?)?;
    let source = dib_for_blend(ctx, API, dc_ref_of(ctx.dll(), API, source_dc)?)?;
    if target.layout.depth() != Depth::Rgb32 {
        return Err(unsupported(API, Gdi32Case::DestNot32));
    }
    let source_bytes = match source.layout.depth() {
        Depth::Rgb32 => 4usize,
        Depth::Rgb24 => 3usize,
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 | Depth::Rgb555 | Depth::Rgb565 => return Err(unsupported(API, Gdi32Case::SourceNot32Or24)),
    };
    let kr = key & 0xFF;
    let kg = key >> 8 & 0xFF;
    let kb = key >> 16 & 0xFF;
    let stride_t = usize::try_from(target.layout.stride()).map_err(|_| state("行の幅"))?;
    let stride_s = usize::try_from(source.layout.stride()).map_err(|_| state("行の幅"))?;
    let sw = i64::from(source.layout.width());
    let dx0 = i64::from(x.cast_signed());
    let dy0 = i64::from(y.cast_signed());
    let width = i64::from(width);
    let height = i64::from(height);
    let swidth = i64::from(swidth);
    let sheight = i64::from(sheight);
    let area = BlendArea { x: dx0, y: dy0, width, height, sx: i64::from(sx.cast_signed()), sy: i64::from(sy.cast_signed()), swidth, sheight };
    let spots = blend_spots(&target.layout, target.bits.get(), stride_t, &area)?;
    for (addr, src_x, src_y) in spots {
        // 転送元の画素を読む。面の外はキーに一致しないとして RGB 0 とみなす。
        let mut sb = 0u8;
        let mut sg = 0u8;
        let mut sr = 0u8;
        let source_addr = if src_x >= 0 && src_x < sw { memory_row_of(&source.layout, src_y) } else { None }
            .and_then(|mem_row| pixel_offset(mem_row, stride_s, src_x, source_bytes))
            .and_then(|offset| usize::try_from(source.bits.get()).ok()?.checked_add(offset))
            .and_then(|addr| u32::try_from(addr).ok());
        if let Some(source_addr) = source_addr
            && let Some(bytes) = abi::read_vec(ctx.core().process, ctx.env(), Va::new(source_addr), source_bytes).or_none()?
        {
            sb = bytes.first().copied().unwrap_or(0);
            sg = bytes.get(1).copied().unwrap_or(0);
            sr = bytes.get(2).copied().unwrap_or(0);
        }
        // キーに一致する画素は写さない。
        if u32::from(sb) == kb && u32::from(sg) == kg && u32::from(sr) == kr {
            continue;
        }
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &[sb, sg, sr, 0]).or_unsupported(API, Gdi32Case::UnwritablePixelMemory)?;
    }
    Ok(Reply::Return(TRUE))
}
