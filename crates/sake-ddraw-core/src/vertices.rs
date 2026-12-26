//! 画面の座標の頂点の読みと、座標の固定小数点。描く計算は [`sake_raster::soft3d::paint`]。

use sake_raster::fixed3d::fvf_stride;
use sake_raster::soft3d::light::Bare;
use sake_raster::soft3d::vertex::Vertex;

/// D3DFVF_TLVERTEX の頂点の大きさ: sx sy sz rhw color specular tu tv の 8 語。
pub const TL_BYTES: usize = 32;

/// 座標の固定小数点の小数の桁: 値 × 2^32 を i128 で持つ。f32 の座標は仮数 24 ビットなので正確に入る。
const SHIFT: u32 = 32;

/// f32 のビットから固定小数点 (値 × 2^32) へ。仮数の切り捨てが要るほど小さい値は 0 の側へ丸める。
///
/// NaN と無限と、固定小数点に入らない大きさは `None`。
#[must_use]
pub fn fixed(bits: u32) -> Option<i128> {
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
        let up = u32::try_from(shift).ok()?;
        // 上の桁が失われる大きさは表せない。
        mantissa.checked_shl(up).filter(|shifted| shifted >> up == mantissa)?
    } else {
        // 桁落ちする分は切り捨てる (落ちる桁は多くても 117)。
        mantissa.checked_shr(u32::try_from(shift.checked_neg()?).ok()?)?
    };
    Some(if sign == 0 { magnitude } else { magnitude.checked_neg()? })
}

/// 頂点の先頭の 32 バイト (D3DFVF_TLVERTEX) を読む。足りなければ `None`。
#[must_use]
pub fn vertex(bytes: &[u8]) -> Option<Vertex> {
    let [x, y, z, rhw, color, specular, u, v] = *bytes.get(..TL_BYTES)?.as_chunks::<4>().0 else { return None };
    let float = f32::from_le_bytes;
    Some(Vertex { at: [float(x), float(y)], z: float(z), rhw: float(rhw), color: u32::from_le_bytes(color), specular: u32::from_le_bytes(specular), texture: [float(u), float(v)] })
}

/// 頂点の並びの先頭の `count` 個。並びが短ければ `None`。
#[must_use]
pub fn vertices(bytes: &[u8], count: usize) -> Option<Vec<Vertex>> {
    let whole = bytes.get(..count.checked_mul(TL_BYTES)?)?;
    whole.as_chunks::<TL_BYTES>().0.iter().map(|one| vertex(one)).collect()
}

/// 16 ビットの索引の並び `indices` で `verts` を並べ替える。頂点の数を超える索引があれば `None`。端の 1 バイトは数えない。
#[must_use]
pub fn picked<T: Copy>(verts: &[T], indices: &[u8]) -> Option<Vec<T>> {
    indices.as_chunks::<2>().0.iter().map(|pair| verts.get(usize::from(u16::from_le_bytes(*pair))).copied()).collect()
}

/// 16 ビットの索引の並び `indices` が一度も指さない頂点。
#[must_use]
pub fn unpicked<T: Copy>(verts: &[T], indices: &[u8]) -> Vec<T> {
    let mut named = vec![false; verts.len()];
    for pair in indices.as_chunks::<2>().0 {
        if let Some(slot) = named.get_mut(usize::from(u16::from_le_bytes(*pair))) {
            *slot = true;
        }
    }
    let mut left = Vec::new();
    for (vertex, named) in verts.iter().zip(named) {
        if !named {
            left.push(*vertex);
        }
    }
    left
}

/// 多角形の符号付きの面積の二倍 (2^64 倍)。画面の座標で時計回りなら正。座標が固定小数点に入らないか、積が溢れれば `None`。
#[must_use]
pub fn twice_area(points: &[[f32; 2]]) -> Option<i128> {
    let Some((&[x, y], rest)) = points.split_first() else { return Some(0) };
    let away = |to: f32, from: f32| fixed(to.to_bits())?.checked_sub(fixed(from.to_bits())?);
    let mut area = 0i128;
    for &[[x0, y0], [x1, y1]] in rest.array_windows::<2>() {
        let turned = away(x0, x)?.checked_mul(away(y1, y)?)?.checked_sub(away(x1, x)?.checked_mul(away(y0, y)?)?)?;
        area = area.checked_add(turned)?;
    }
    Some(area)
}

/// 変換前の座標 (D3DFVF_XYZ) の頂点。どの値もビットのまま持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unplaced {
    /// 位置。
    pub at: [u32; 3],
    /// 法線。形に法線が無ければ 0。
    pub normal: [u32; 3],
    /// 色。形に色が無ければ白。
    pub color: u32,
    /// 鏡面の色。形に無ければ 0。
    pub specular: u32,
    /// 最初の組のテクスチャの座標。組が無ければ 0。
    pub texture: [u32; 2],
}

impl Unplaced {
    /// 灯す計算の受け取る形。
    #[must_use]
    pub fn bare(&self) -> Bare {
        Bare { at: self.at.map(f32::from_bits), normal: self.normal.map(f32::from_bits), color: self.color, specular: self.specular }
    }
}

/// 頂点の `index` 番目の語。
fn word(chunk: &[[u8; 4]], index: usize) -> Option<u32> {
    chunk.get(index).copied().map(u32::from_le_bytes)
}

/// 並びを `fvf` の形の頂点の語に分ける。大きさの無い形は `None`。
fn split(bytes: &[u8], fvf: u32) -> Option<std::slice::Chunks<'_, [u8; 4]>> {
    let words = usize::try_from(fvf_stride(fvf) / 4).ok().filter(|words| *words != 0)?;
    Some(bytes.as_chunks::<4>().0.chunks(words))
}

/// 変換前の座標の頂点の並びを読む。位置・法線・予約の語・色・鏡面の色・テクスチャの座標の順。
#[must_use]
pub fn unplaced(bytes: &[u8], fvf: u32) -> Option<Vec<Unplaced>> {
    let has = |bit: u32| usize::from(fvf & bit != 0);
    let diffuse_at = 3usize.saturating_add(has(0x10).saturating_mul(3)).saturating_add(has(0x20));
    let specular_at = diffuse_at.saturating_add(has(0x40));
    let uv_at = specular_at.saturating_add(has(0x80));
    let mut read = Vec::new();
    for chunk in split(bytes, fvf)? {
        let word = |index| word(chunk, index);
        let normal = if fvf & 0x10 != 0 { [word(3)?, word(4)?, word(5)?] } else { [0; 3] };
        let color = if fvf & 0x40 != 0 { word(diffuse_at)? } else { 0xffff_ffff };
        let specular = if fvf & 0x80 != 0 { word(specular_at)? } else { 0 };
        let texture = if fvf >> 8 & 0x0f != 0 { [word(uv_at)?, word(uv_at.saturating_add(1))?] } else { [0; 2] };
        read.push(Unplaced { at: [word(0)?, word(1)?, word(2)?], normal, color, specular, texture });
    }
    Some(read)
}

/// 画面の座標 (D3DFVF_XYZRHW) の頂点の並びを読む。x・y・z・rhw・色・鏡面の色・テクスチャの座標の順。
#[must_use]
pub fn screen(bytes: &[u8], fvf: u32) -> Option<Vec<Vertex>> {
    let has = |bit: u32| usize::from(fvf & bit != 0);
    let diffuse_at = 4usize;
    let specular_at = diffuse_at.saturating_add(has(0x40));
    let uv_at = specular_at.saturating_add(has(0x80));
    let mut read = Vec::new();
    for chunk in split(bytes, fvf)? {
        let word = |index| word(chunk, index);
        let float = |index| word(index).map(f32::from_bits);
        let color = if fvf & 0x40 != 0 { word(diffuse_at)? } else { 0xffff_ffff };
        let specular = if fvf & 0x80 != 0 { word(specular_at)? } else { 0 };
        let texture = if fvf >> 8 & 0x0f != 0 { [float(uv_at)?, float(uv_at.saturating_add(1))?] } else { [0.0; 2] };
        read.push(Vertex { at: [float(0)?, float(1)?], z: float(2)?, rhw: float(3)?, color, specular, texture });
    }
    Some(read)
}

#[cfg(test)]
mod tests;
