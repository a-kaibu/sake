//! 装置に渡る語のままの、行列と頂点の形の決まり (Direct3D 7 から 9 で同じ)。

/// FVF の頂点一つの大きさ (バイト)。位置は XYZ (0x2) が 12・XYZRHW (0x4) が 16、
/// NORMAL (0x10) は 12・DIFFUSE (0x40) は 4・SPECULAR (0x80) は 4、テクスチャは組ごとに 8。
/// 分からない位置の形は 0 とする (実機は FVF 0 のバッファも作れる — d3d7vb.golden の cvb-fvf0)。
#[must_use]
pub fn fvf_stride(fvf: u32) -> u32 {
    let position: u32 = match fvf & 0x0e {
        0x02 => 12,
        0x04 => 16,
        _ => 0,
    };
    let normal: u32 = if fvf & 0x10 != 0 { 12 } else { 0 };
    let diffuse: u32 = if fvf & 0x40 != 0 { 4 } else { 0 };
    let specular: u32 = if fvf & 0x80 != 0 { 4 } else { 0 };
    let textures = fvf.checked_shr(8).unwrap_or(0) & 0x0f;
    position
        .saturating_add(normal)
        .saturating_add(diffuse)
        .saturating_add(specular)
        .saturating_add(textures.saturating_mul(8))
}

/// 行列の積 — 引数×現在 の順で、各演算を単精度で丸めながら左から順に足す
/// (MultiplyTransform と同じ規則 — 実機: d3d7xform.golden)。
#[must_use]
pub fn mat_mul(a: &[u32; 16], b: &[u32; 16]) -> [u32; 16] {
    let mut collected = Vec::with_capacity(16);
    for row in a.as_chunks::<4>().0 {
        for j in 0..4usize {
            let mut acc = 0.0f32;
            let column = b.iter().skip(j).step_by(4);
            for (x, y) in row.iter().zip(column) {
                acc += f32::from_bits(*x) * f32::from_bits(*y);
            }
            collected.push(acc.to_bits());
        }
    }
    let mut out = [0u32; 16];
    for (slot, value) in out.iter_mut().zip(collected.iter()) {
        *slot = *value;
    }
    out
}
