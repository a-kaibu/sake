//! 平面と、色の調整。

use core::cmp::Ordering;

use crate::win::float::{Floats, Raised, Single, Wide};
use super::vector::{over_length, reciprocal_length, refined};

/// 0.5。
const HALF: u32 = 0x3F00_0000;
/// 明るさの重み (赤・緑・青): 0.2125、0.7154、0.0721。
const LUMINANCE: [u32; 3] = [0x3E59_999A, 0x3F37_2474, 0x3D93_A92A];

/// 点 `point` を通り、法線が `normal` の平面。
///
/// # 契約
/// - 後: 法線と、点を通る距離の平面。法線の長さは 1 にしない @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 3], [Single; 3]) -> [Single; 4])]
pub(super) fn from_point_normal(point: [Single; 3], normal: [Single; 3]) -> [Single; 4] {
    let ([px, py, pz], [nx, ny, nz]) = (point.map(Single::wide), normal);
    let distance = (-((px * nx + py * ny) + pz * nz)).single();
    [nx, ny, nz, distance].map(Single::copied)
}

/// 三点を通る平面。
///
/// # 契約
/// - 後: 三点を通る、法線の長さが 1 の平面 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 3], [Single; 3], [Single; 3]) -> [Single; 4])]
pub(super) fn from_points([ax, ay, az]: [Single; 3], [bx, by, bz]: [Single; 3], [cx, cy, cz]: [Single; 3]) -> [Single; 4] {
    let (ux, uy, uz) = (ax - bx, ay - by, az - bz);
    let (vx, vy, vz) = (ax - cx, ay - cy, az - cz);
    let normal = [vz * uy - uz * vy, vx * uz - ux * vz, vy * ux - uy * vx];
    let [nx, ny, nz] = normal;
    let scale = reciprocal_length((nx * nx + nz * nz) + ny * ny);
    let [nx, ny, nz] = normal.map(|value| value * scale);
    [nx, ny, nz, -(ax * nx + (ay * ny + nz * az))]
}

/// 平面の正規化 (法線の長さを 1 にする)。
///
/// # 契約
/// - 後: 法線の長さが 1 の平面。法線が短すぎるか NaN なら 0 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, [Single; 4]) -> [Single; 4])]
pub(super) fn normalize(floats: Floats, [a, b, c, d]: [Single; 4]) -> [Single; 4] {
    over_length(floats, [a, b, c, d], [a, b, c])
}

/// 交点の計算が、呼ぶ前から登録に残っていた値 `lanes` に起こす旗。実機は点を xmm5 と xmm6 の下の二つの欄だけに読み、四つの欄を
/// まとめて計算するので、上の二つの欄に残った非正規化数と SNaN の例外が残る。
///
/// # 契約
/// - 後: 値のそれぞれに 0 を足す計算が起こす旗 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも (旗だけを使う)
#[flux_rs::spec(fn([Single; 4]) -> Raised)]
pub(super) fn left_lanes(lanes: [Single; 4]) -> Raised {
    Raised::of(&lanes.map(|lane| lane + lane.like(0)))
}

/// 平面と、`from` と `to` を通る直線の交点。平行か NaN なら、そこまでに起きた旗。
///
/// # 契約
/// - 拒む: 直線が平面と平行か NaN なら、そこまでに起きた旗
/// - 後: 直線の上で平面に乗る点 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 4], [Single; 3], [Single; 3]) -> Result<[Single; 3], Raised>)]
pub(super) fn intersect_line([a, b, c, d]: [Single; 4], from: [Single; 3], to: [Single; 3]) -> Result<[Single; 3], Raised> {
    let along = |[x, y, z]: [Single; 3]| (a * x + c * z) + (b * y + b.like(0));
    let (start, end) = (along(from), along(to));
    let slope = -(start - end);
    // 平行でも、面までの距離の計算の旗が残る。
    let distance = start + d;
    let (order, raised) = slope.order(slope.like(0));
    if !matches!(order, Some(Ordering::Less | Ordering::Greater)) {
        return Err(raised.with(Raised::of(&[distance])));
    }
    let at = distance * refined(slope).after(raised);
    // 四つ目の欄は 0 で、`at` が無限大なら 0 × 無限大の旗だけが残る。
    let at = at.after(Raised::of(&[at * at.like(0)]));
    let ([fx, fy, fz], [tx, ty, tz]) = (from, to);
    Ok([fx - (tx - fx) * at, fy - (ty - fy) * at, fz - (tz - fz) * at])
}

/// 赤・緑・青を、`from` からの差を `rate` 倍にした色。倍率は赤だけ登録に読んでから掛ける。
///
/// # 契約
/// - 後: `from` からの差を `rate` 倍にした色で、不透明度はそのまま @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 4], Wide, Single) -> [Single; 4])]
fn faded([red, green, blue, alpha]: [Single; 4], from: Wide, rate: Single) -> [Single; 4] {
    let apart = |part: Single| part.wide() - from;
    let near = |apart: Wide| (from + apart).single();
    [near(rate.wide() * apart(red)), near(rate * apart(green)), near(rate * apart(blue)), alpha.copied()]
}

/// 色の彩度を `saturation` 倍にする (0 なら明るさだけの灰色)。
///
/// # 契約
/// - 後: 明るさだけの灰色からの差を `saturation` 倍にした色 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 4], Single) -> [Single; 4])]
pub(super) fn saturate([red, green, blue, alpha]: [Single; 4], saturation: Single) -> [Single; 4] {
    let [wr, wg, wb] = LUMINANCE.map(|bits| red.like(bits).wide());
    let grey = ((red.wide() * wr + green.wide() * wg) + blue.wide() * wb).stored();
    faded([red, green, blue, alpha], grey, saturation)
}

/// 色の対比を `contrast` 倍にする (0 なら 50% の灰色)。
///
/// # 契約
/// - 後: 50% の灰色からの差を `contrast` 倍にした色 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 4], Single) -> [Single; 4])]
pub(super) fn contrast([red, green, blue, alpha]: [Single; 4], contrast: Single) -> [Single; 4] {
    let half = red.like(HALF).wide();
    faded([red, green, blue, alpha], half, contrast)
}
