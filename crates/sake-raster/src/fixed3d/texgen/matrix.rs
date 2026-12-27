//! 座標の行列の掛け算と、戻しと解き。

use super::*;

/// 頂点の組 `sets` の `index` 番目の、行のベクトル。
///
/// # 契約
/// - 後: 組の数、1、残りは 0。無い組はどれも 0 (Direct3D 8)、数が一つの組は 0 に続く残り @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn row(sets: &[&[u32]], index: u32) -> [f32; 4] {
    let words = sets.get(sake_mem::guest::host_len(index)).copied().absent_default(Absent::PastEnd);
    let mut made = [0.0; 4];
    for (value, word) in made.iter_mut().zip(words.iter().map(|word| f32::from_bits(*word)).chain([1.0])) {
        *value = word;
    }
    match (words.len(), made) {
        (0, _) => [0.0; 4],
        (1, [_, _, z, q]) => [0.0, 0.0, z, q],
        (_, made) => made,
    }
}

/// 組 `index` の三つ目の値。三つ以上の値を持たない組は 0。
///
/// # 契約
/// - 後: 組の三つ目の値 @test(sake::guests d3d8psdep::the_default_host_matches_windows)
pub(super) fn third(sets: &[&[u32]], index: u32) -> f32 {
    f32::from_bits(sets.get(sake_mem::guest::host_len(index)).and_then(|words| words.get(2)).copied().absent(Absent::PastEnd, 0))
}

/// 列 `[a, b, c, d]` の行列式。
///
/// # 契約
/// - 後: 初めの二列と残りの二列の小行列式の積の和 @test(sake::guests d3d8rules::the_default_host_matches_windows) @kani(fixed3d_volumes)
pub(in crate::fixed3d) const fn volume([[a0, a1, a2, a3], [b0, b1, b2, b3], [c0, c1, c2, c3], [d0, d1, d2, d3]]: [[f64; 4]; 4]) -> f64 {
    (a0 * b1 - a1 * b0) * (c2 * d3 - c3 * d2) - (a0 * b2 - a2 * b0) * (c1 * d3 - c3 * d1) + (a0 * b3 - a3 * b0) * (c1 * d2 - c2 * d1)
        + (a1 * b2 - a2 * b1) * (c0 * d3 - c3 * d0) - (a1 * b3 - a3 * b1) * (c0 * d2 - c2 * d0) + (a2 * b3 - a3 * b2) * (c0 * d1 - c1 * d0)
}

/// 法線 `normal` の、逆行列 `back` でのカメラの空間の向き。
///
/// # 契約
/// - 後: 逆行列の転置を (法線、0) に掛けた初めの三つを、単精度で x、y、z の順に足した値。行列の最後の列も効く (D3D8.STAGE.NORMAL) @test(sake::guests d3d8rules::the_default_host_matches_windows) @test(sake::guests d3d8process::the_default_host_matches_windows)
pub(in crate::fixed3d) fn turned([nx, ny, nz]: [f32; 3], back: &Matrix) -> [f32; 3] {
    let [xx, xy, xz, _, yx, yy, yz, _, zx, zy, zz, _, ..] = *back;
    [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]].map(|[x, y, z]| x * nx + y * ny + z * nz)
}

/// 行列 `matrix` の逆行列。
///
/// # 契約
/// - 後: 倍精度のクラメルの式の解を単精度へ丸めた行列 @test(sake::guests d3d8process::the_default_host_matches_windows)
pub(in crate::fixed3d) fn undone(matrix: &Matrix) -> Matrix {
    let [a0, b0, c0, d0, a1, b1, c1, d1, a2, b2, c2, d2, a3, b3, c3, d3] = matrix.map(f64::from);
    let (a, b, c, d) = ([a0, a1, a2, a3], [b0, b1, b2, b3], [c0, c1, c2, c3], [d0, d1, d2, d3]);
    let whole = volume([a, b, c, d]);
    let [x, y, z, w] = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
        .map(|row| [[row, b, c, d], [a, row, c, d], [a, b, row, d], [a, b, c, row]].map(|columns| narrow(volume(columns) / whole)));
    let ([xx, yx, zx, wx], [xy, yy, zy, wy], [xz, yz, zz, wz], [xw, yw, zw, ww]) = (x, y, z, w);
    [xx, xy, xz, xw, yx, yy, yz, yw, zx, zy, zz, zw, wx, wy, wz, ww]
}

/// 行列 `matrix` を掛けると、与えた列になる列。
///
/// # 契約
/// - 後: 逆行列 ([`undone`]) を単精度で掛けた値 @test(sake::guests d3d8rules::the_default_host_matches_windows)
pub(in crate::fixed3d) fn solved(matrix: &Matrix, [a, b, c, d]: [f32; 4]) -> [f32; 4] {
    let [xx, xy, xz, xw, yx, yy, yz, yw, zx, zy, zz, zw, wx, wy, wz, ww] = undone(matrix);
    [[xx, xy, xz, xw], [yx, yy, yz, yw], [zx, zy, zz, zw], [wx, wy, wz, ww]].map(|[x, y, z, w]| x * a + y * b + z * c + w * d)
}
