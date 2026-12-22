//! ベクトルの正規化と、行列での変換。

use core::cmp::Ordering;

use crate::guest::Va;

use super::float::{Floats, Raised, Single};
use super::matrix::{Matrix, paired, transpose};

/// 長さの二乗がこれより小さい三成分までのベクトルは 0 にする: 2^-46 (単精度の計算機イプシロン 2^-23 の二乗)。
const SHORTEST: u32 = 0x2880_0000;
/// 四つずつまとめて計算する配列の最も短い長さ。
const SHORTEST_BULK: u32 = 11;
/// 0.5。
const HALF: u32 = 0x3F00_0000;
/// 3。
const THREE: u32 = 0x4040_0000;

/// 長さの二乗 `square` から、長さの逆数。
///
/// # 契約
/// - 後: 平方根の逆数の近似を一回直した値 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Single) -> Single)]
pub(super) fn reciprocal_length(square: Single) -> Single {
    let near = square.reciprocal_root();
    (square.like(HALF) * near) * (square.like(THREE) - (square * near) * near)
}

/// 二成分のベクトルの正規化。
///
/// # 契約
/// - 後: 長さ 1 のベクトル。長さの二乗が 2^-46 より小さければ 0 (NaN は残る) @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, [Single; 2]) -> [Single; 2])]
pub(super) fn normalize2(floats: Floats, [x, y]: [Single; 2]) -> [Single; 2] {
    let square = x * x + y * y;
    let (order, raised) = square.order(square.like(SHORTEST));
    if order == Some(Ordering::Less) {
        return [floats.zero().after(raised); 2];
    }
    let scale = reciprocal_length(square).after(raised);
    [x * scale, scale * y]
}

/// 三成分のベクトル `along` の長さで `values` を割る。短すぎるか NaN なら 0 にする。
///
/// # 契約
/// - 後: `along` の長さで割った値。長さの二乗が 2^-46 より小さいか NaN なら 0 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, [Single; N], [Single; 3]) -> [Single; N])]
pub(super) fn over_length<const N: usize>(floats: Floats, values: [Single; N], [x, y, z]: [Single; 3]) -> [Single; N] {
    let square = (x * x + y * y) + z * z;
    let (order, raised) = square.order(square.like(SHORTEST));
    if !matches!(order, Some(Ordering::Greater | Ordering::Equal)) {
        return [floats.zero().after(raised); N];
    }
    let scale = reciprocal_length(square).after(raised);
    values.map(|value| value * scale)
}

/// 三成分のベクトルの正規化。
///
/// # 契約
/// - 後: 長さ 1 のベクトル。長さの二乗が 2^-46 より小さいか NaN なら 0 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, [Single; 3]) -> [Single; 3])]
pub(super) fn normalize3(floats: Floats, vector: [Single; 3]) -> [Single; 3] {
    over_length(floats, vector, vector)
}

/// 四成分のベクトルと四元数の正規化。
///
/// # 契約
/// - 後: 長さ 1 のベクトル。短くても 0 にしない @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 4]) -> [Single; 4])]
pub(super) fn normalize4([x, y, z, w]: [Single; 4]) -> [Single; 4] {
    let square = paired([x * x, y * y, z * z, w * w]);
    let near = square.reciprocal_root();
    let scale = (square.like(HALF) * near) * (square.like(THREE) - square * (near * near));
    [x, y, z, w].map(|value| value * scale)
}

/// 行列での変換の計算の順。二つの項が共に NaN のとき、どちらの NaN が残るかは順で決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// 行列の番地が 16 の倍数。
    Aligned,
    /// 行列の番地が 16 の倍数でない。
    Unaligned,
    /// 長い配列の、まとめて計算する部分 (番地の揃いによらない)。
    Bulk,
}

impl Route {
    /// 番地 `matrix` の行列で一つずつ変換する順。
    ///
    /// # 契約
    /// - 後: 番地が 16 の倍数かで決まる順 @kani(d3dx_bulk_elements)
    ///
    /// 篩型で絞らない: 番地はどの値でも (余りを見るだけ)
    #[flux_rs::spec(fn(Va) -> Route)]
    pub(super) const fn of(matrix: Va) -> Route {
        if matrix.get().is_multiple_of(16) { Route::Aligned } else { Route::Unaligned }
    }
}

/// `count` 個の配列のうち、まとめて計算する先頭の要素の数。
///
/// # 契約
/// - 後: 11 個より少なければ 0、でなければ 4 の倍数へ切り捨てた数で、`count` を超えない @kani(d3dx_bulk_elements)
///
/// 篩型で絞らない: 数はどの値でも (`count` を超えないことは Kani が確かめる)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn bulk(count: u32) -> u32 {
    if count < SHORTEST_BULK { 0 } else { count / 4 * 4 }
}

/// 四成分のベクトルの変換。
///
/// # 契約
/// - 後: ベクトルと行列の積。どの NaN が残るかまで順のとおり @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 4], &Matrix, Route) -> [Single; 4])]
pub(super) fn transform4([x, y, z, w]: [Single; 4], matrix: &Matrix, route: Route) -> [Single; 4] {
    transpose(*matrix).map(|[a, b, c, d]| match route {
        Route::Aligned => (w * d + z * c) + (y * b + x * a),
        Route::Unaligned => (d * w + c * z) + (b * y + a * x),
        Route::Bulk => ((x * a + y * b) + z * c) + w * d,
    })
}

/// 点 (w は 1) と行列の列の積の和。
///
/// # 契約
/// - 後: 積の和に平行移動を足した値 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 3], [Single; 4], Route) -> Single)]
fn along3([x, y, z]: [Single; 3], [a, b, c, d]: [Single; 4], route: Route) -> Single {
    match route {
        Route::Aligned => (y * b + x * a) + (z * c + d),
        Route::Unaligned => (b * y + a * x) + (c * z + d),
        Route::Bulk => ((x * a + y * b) + z * c) + d,
    }
}

/// 平面の上の点 (z は 0、w は 1) と行列の列の積の和。
///
/// # 契約
/// - 後: 積の和に平行移動を足した値 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 2], [Single; 4], Route) -> Single)]
fn along2([x, y]: [Single; 2], [a, b, _, d]: [Single; 4], route: Route) -> Single {
    match route {
        Route::Aligned | Route::Unaligned => (x * a + d) + y * b,
        Route::Bulk => (x * a + y * b) + d,
    }
}

/// 逆数の近似を一回直したもの。
///
/// # 契約
/// - 後: 逆数の近似を一回直した値 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Single) -> Single)]
pub(super) fn refined(value: Single) -> Single {
    let near = value.reciprocal();
    (near + near) - (near * value) * near
}

/// 点 (w は 1) の変換。
///
/// # 契約
/// - 後: w を 1 とした点と行列の積 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 3], &Matrix, Route) -> [Single; 4])]
pub(super) fn transform3(point: [Single; 3], matrix: &Matrix, route: Route) -> [Single; 4] {
    transpose(*matrix).map(|column| along3(point, column, route))
}

/// 平面の上の点 (z は 0、w は 1) の変換。
///
/// # 契約
/// - 後: z を 0、w を 1 とした点と行列の積 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 2], &Matrix, Route) -> [Single; 4])]
pub(super) fn transform2(point: [Single; 2], matrix: &Matrix, route: Route) -> [Single; 4] {
    transpose(*matrix).map(|column| along2(point, column, route))
}

/// 点を変換して w で割った座標。一つずつの順は四つの成分の逆数をまとめて求めてから w のものを使い、まとめて計算する順は
/// 使う成分だけを計算する (残る例外の旗が違う)。
///
/// # 契約
/// - 後: 変換した点の x・y・z を w で割った座標 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 3], &Matrix, Route) -> [Single; 3])]
pub(super) fn coord3(point: [Single; 3], matrix: &Matrix, route: Route) -> [Single; 3] {
    match route {
        Route::Aligned | Route::Unaligned => {
            let moved = transform3(point, matrix, route);
            let scales = moved.map(refined);
            let [_, _, _, scale] = scales;
            let [x, y, z, w] = moved.map(|value| scale * value);
            let raised = Raised::of(&scales).with(Raised::of(&[w]));
            [x, y, z].map(|value| value.after(raised))
        }
        Route::Bulk => {
            let [first, second, third, last] = transpose(*matrix);
            let scale = refined(along3(point, last, route));
            [first, second, third].map(|column| along3(point, column, route) * scale)
        }
    }
}

/// 平面の上の点を変換して w で割った座標。
///
/// # 契約
/// - 後: 変換した点の x・y を w で割った座標 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 2], &Matrix, Route) -> [Single; 2])]
pub(super) fn coord2(point: [Single; 2], matrix: &Matrix, route: Route) -> [Single; 2] {
    match route {
        Route::Aligned | Route::Unaligned => {
            let moved = transform2(point, matrix, route);
            let [_, _, _, w] = moved;
            let near = w.reciprocal();
            let scale = (near + near) - (near * near) * w;
            let [x, y, z, w] = moved.map(|value| value * scale);
            let raised = Raised::of(&[z, w]);
            [x, y].map(|value| value.after(raised))
        }
        Route::Bulk => {
            let [first, second, _, last] = transpose(*matrix);
            let scale = refined(along2(point, last, route));
            [first, second].map(|column| along2(point, column, route) * scale)
        }
    }
}

/// 向き (w は 0) の変換。
///
/// # 契約
/// - 後: w を 0 とした向きと行列の積の x・y・z @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 3], &Matrix, Route) -> [Single; 3])]
pub(super) fn normal3([x, y, z]: [Single; 3], matrix: &Matrix, route: Route) -> [Single; 3] {
    let columns = transpose(*matrix);
    match route {
        Route::Aligned | Route::Unaligned => {
            let [x, y, z, w] = columns.map(|[a, b, c, _]| if route == Route::Aligned { (y * b + x * a) + z * c } else { (b * y + a * x) + c * z });
            let raised = Raised::of(&[w]);
            [x, y, z].map(|value| value.after(raised))
        }
        Route::Bulk => {
            let [first, second, third, _] = columns;
            [first, second, third].map(|[a, b, c, _]| (x * a + y * b) + z * c)
        }
    }
}

/// 平面の上の向きの変換。
///
/// # 契約
/// - 後: z と w を 0 とした向きと行列の積の x・y @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 2], &Matrix, Route) -> [Single; 2])]
pub(super) fn normal2([x, y]: [Single; 2], matrix: &Matrix, route: Route) -> [Single; 2] {
    let columns = transpose(*matrix);
    let along = |[a, b, ..]: [Single; 4]| x * a + y * b;
    match route {
        Route::Aligned | Route::Unaligned => {
            let [x, y, z, w] = columns.map(along);
            let raised = Raised::of(&[z, w]);
            [x, y].map(|value| value.after(raised))
        }
        Route::Bulk => {
            let [first, second, ..] = columns;
            [first, second].map(along)
        }
    }
}
