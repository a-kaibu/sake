//! 球の見え方 (ComputeSphereVisibility)。錐台の面と球の距離を数える。

/// 錐台を、切り取る座標のどの範囲とするか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volume {
    /// Direct3D 7: x と y が -w から w、z が 0 から w。
    Clip,
    /// Direct3D 5・6: ビューポートの箱を 0 から w の範囲へ写した後。
    Unit,
}

/// 面の式 `a x + b y + c z + d` (左・右・上・下・前・奥の順)。中側は 0 以上。
pub type Planes = [[f32; 4]; 6];

/// 行ベクトル×行列の合成行列 `total` の錐台。
#[must_use]
pub fn frustum(total: &[u32; 16], volume: Volume) -> Planes {
    let [m0, m1, m2, m3, m4, m5, m6, m7, m8, m9, m10, m11, m12, m13, m14, m15] = total.map(f32::from_bits);
    let (x, y, z, w) = ([m0, m4, m8, m12], [m1, m5, m9, m13], [m2, m6, m10, m14], [m3, m7, m11, m15]);
    let mix = |[a, b, c, d]: [f32; 4], own: f32, far: f32| [own * a + far * w[0], own * b + far * w[1], own * c + far * w[2], own * d + far * w[3]];
    let near = mix(z, 1.0, 0.0);
    let back = mix(z, -1.0, 1.0);
    match volume {
        Volume::Clip => [mix(x, 1.0, 1.0), mix(x, -1.0, 1.0), mix(y, -1.0, 1.0), mix(y, 1.0, 1.0), near, back],
        Volume::Unit => [mix(x, 1.0, 0.0), mix(x, -1.0, 1.0), mix(y, -1.0, 1.0), mix(y, 1.0, 0.0), near, back],
    }
}

/// 中心と面の、面の法線の長さで割った距離。
fn distance([a, b, c, d]: [f32; 4], [x, y, z]: [f32; 3]) -> f32 {
    (a * x + b * y + c * z + d) / (a * a + b * b + c * c).sqrt()
}

/// Direct3D 7 の答え: 番号 idx の面と交われば 1<<idx、完全に外ならさらに 0x1000<<idx。
/// 交わりは二乗の比較なので、負の半径でも同じ並びになる (実機: d3d7csv.golden)。
#[must_use]
pub fn visibility7(planes: &Planes, center: [f32; 3], radius: f32) -> u32 {
    let bits = [0x1001u32, 0x2002, 0x4004, 0x8008, 0x1_0010, 0x2_0020];
    let mut found = 0;
    for (plane, bit) in planes.iter().zip(bits) {
        let distance = distance(*plane, center);
        if distance * distance < radius * radius {
            found |= bit & 0x3f;
        } else if distance < -radius {
            found |= bit;
        }
    }
    found
}

/// Direct3D 6 の答え: 全体が下位 2 ビット、番号 idx の面が 2+2idx からの 2 ビット。1 は交わる、2 は外。
/// 全体は面の答えのうち大きいもの。距離が -半径より小さければ外、そうでなく半径+0.5 より小さければ交わる
/// (実機: d3d6vb.golden)。
#[must_use]
pub fn visibility6(planes: &Planes, center: [f32; 3], radius: f32) -> u32 {
    let mut found = 0;
    let mut whole = 0;
    for (plane, at) in planes.iter().zip([2u32, 4, 6, 8, 10, 12]) {
        let distance = distance(*plane, center);
        let level = if distance < -radius {
            2
        } else if distance < radius + 0.5 {
            1
        } else {
            0
        };
        found |= level << at;
        whole = whole.max(level);
    }
    found | whole
}

#[cfg(test)]
mod tests;
