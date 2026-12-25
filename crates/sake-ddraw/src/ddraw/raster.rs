//! ゲストの頂点の読みと、座標の固定小数点。描く計算は [`sake_raster::soft3d::paint`]。

use super::desc::{Layout, Tlvertex};
use sake_raster::soft3d::vertex::Vertex;

/// 座標の固定小数点: 値 × 2^32 を i128 で。f32 の座標は仮数 24 ビットなので正確に入る。
const SHIFT: u32 = 32;

/// f32 のビットから固定小数点 (値 × 2^32) へ。仮数の切り捨てが要るほど小さい値は丸める (実用の座標では起きない)。
pub(super) fn fixed(bits: u32) -> Option<i128> {
    let sign = bits >> 31;
    let exp = (bits >> 23) & 0xff;
    let frac = bits & 0x7f_ffff;
    if exp == 0xff {
        return None;
    }
    if exp == 0 && frac == 0 {
        return Some(0);
    }
    let (mantissa, base) = if exp == 0 { (i128::from(frac), -149i32) } else { (i128::from((1u32 << 23) | frac), i32::try_from(exp).ok()?.checked_sub(150)?) };
    let shift = base.checked_add(i32::try_from(SHIFT).ok()?)?;
    let magnitude = if shift >= 0 {
        mantissa.checked_shl(u32::try_from(shift).ok()?)?
    } else {
        let drop = u32::try_from(shift.checked_neg()?).ok()?;
        // 桁落ちする分は切り捨てる (座標の絶対値が十分大きければ正確)
        mantissa.checked_shr(drop)?
    };
    Some(if sign == 0 { magnitude } else { magnitude.checked_neg()? })
}

/// 頂点の 32 バイト (D3DFVF_TLVERTEX) から読む。
pub(super) fn vertex(bytes: &[u8]) -> Option<Vertex> {
    let raw = Tlvertex::read(bytes).ok()?;
    let [x, y, z, rhw, u, v] = [raw.sx, raw.sy, raw.sz, raw.rhw, raw.tu, raw.tv].map(f32::from_bits);
    Some(Vertex { at: [x, y], z, rhw, color: raw.color, specular: raw.specular, texture: [u, v] })
}
