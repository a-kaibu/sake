//! 行列の積・転置・逆行列・行列式と、値を並べるだけの行列。

use core::cmp::Ordering;

use super::float::{Floats, Raised, Single};

/// 四つの値の組 (行列の行か列)。
type Four = [Single; 4];

/// 4 行 4 列の行列 (行ごと)。
pub(super) type Matrix = [Four; 4];

/// ゲストの 16 語の並びの行列。
///
/// # 契約
/// - 後: 4 語ずつが 0 行から順の行 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットはどの値でも (載せるだけ)
#[flux_rs::spec(fn(Floats, [u32; 16]) -> Matrix)]
pub(super) fn read(floats: Floats, words: [u32; 16]) -> Matrix {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = floats.singles(words);
    [[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]]
}

/// 行列の値の、ゲストの 16 語の順の並び。
///
/// # 契約
/// - 後: 0 行から順に並んだ 16 の値で、旗もそのまま @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの値でも (並べ替えるだけ)
#[flux_rs::spec(fn(Matrix) -> [Single; 16])]
pub(super) const fn flat([[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]]: Matrix) -> [Single; 16] {
    [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

/// 単位行列。
///
/// # 契約
/// - 後: 対角が 1 で他が 0 の、旗の無い行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Floats) -> Matrix)]
pub(super) const fn identity(floats: Floats) -> Matrix {
    let (o, i) = (floats.zero(), floats.one());
    [[i, o, o, o], [o, i, o, o], [o, o, i, o], [o, o, o, i]]
}

/// 転置した行列。
///
/// # 契約
/// - 後: 行と列を入れ替えた行列で、二度行うと元に戻る @kani(d3dx_lanes)
///
/// 篩型で絞らない: 並びはどの値でも (並べ替えるだけ)
#[flux_rs::spec(fn(Matrix) -> Matrix)]
pub(super) const fn transpose([[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]]: Matrix) -> Matrix {
    [[a, e, i, m], [b, f, j, n], [c, g, k, o], [d, h, l, p]]
}

/// 答えを同じ場所に書く、転置した行列。
///
/// # 契約
/// - 後: 対角の四つはビットのまま動かず (読みも書きもしないので旗も起きない)、他は写した [`copied`] 値 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Matrix) -> Matrix)]
pub(super) fn transpose_in_place(matrix: Matrix) -> Matrix {
    let [[a, _, _, _], [_, f, _, _], [_, _, k, _], [_, _, _, p]] = matrix;
    let [[_, e, i, m], [b, _, j, n], [c, g, _, o], [d, h, l, _]] = copied(transpose(matrix));
    [[a, e, i, m], [b, f, j, n], [c, g, k, o], [d, h, l, p]]
}

/// 旗 `raised` の起きた後の、同じ行列。
///
/// # 契約
/// - 後: 値は同じで、旗に `raised` を足した行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの値でも (並べ替えるだけ)
#[flux_rs::spec(fn(Matrix, Raised) -> Matrix)]
pub(super) const fn after([first, second, third, [x, y, z, w]]: Matrix, raised: Raised) -> Matrix {
    [first, second, third, [x, y, z, w.after(raised)]]
}

/// x87 の登録を通して写した行列。
///
/// # 契約
/// - 後: 値は同じで、SNaN だけが静かになった行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Matrix) -> Matrix)]
pub(super) fn copied(matrix: Matrix) -> Matrix {
    matrix.map(|row| row.map(Single::copied))
}

/// 平行移動の行列。
///
/// # 契約
/// - 後: 単位行列の 3 行の前の三つが `x`・`y`・`z` @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Single, Single, Single) -> Matrix)]
pub(super) fn translation(floats: Floats, x: Single, y: Single, z: Single) -> Matrix {
    let [first, second, third, [_, _, _, one]] = identity(floats);
    [first, second, third, [x.copied(), y.copied(), z.copied(), one]]
}

/// 拡大の行列。
///
/// # 契約
/// - 後: 対角が `x`・`y`・`z`・1 で他が 0 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Single, Single, Single) -> Matrix)]
pub(super) fn scaling(floats: Floats, x: Single, y: Single, z: Single) -> Matrix {
    let (o, i) = (floats.zero(), floats.one());
    [[x.copied(), o, o, o], [o, y.copied(), o, o], [o, o, z.copied(), o], [o, o, o, i]]
}

/// 四つの項の和を、二つずつ足してから合わせる。
///
/// # 契約
/// - 後: 前の二つの和と後の二つの和の和 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Four) -> Single)]
pub(super) fn paired([a, b, c, d]: Four) -> Single {
    (a + b) + (c + d)
}

/// 四つの項の和を、前から順に足す。
///
/// # 契約
/// - 後: 前から順に足した和 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Four) -> Single)]
fn chained([a, b, c, d]: Four) -> Single {
    ((a + b) + c) + d
}

/// 行 `row` と行列 `right` の積の、項ごとの値 (列ごと)。
///
/// # 契約
/// - 後: 列ごとの、行の値と列の値の積 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Four, &Matrix) -> [[Single; 4]; 4])]
fn terms(row: Four, right: &Matrix) -> [[Single; 4]; 4] {
    transpose(*right).map(|column| times(row, column))
}

/// 積 `left` × `right`。0 行と 3 行は二つずつ、1 行と 2 行は順に足す。
///
/// # 契約
/// - 後: 16 の内積。答えのビットと二つの NaN のどちらが残るかまで実機と同じ @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(&Matrix, &Matrix) -> Matrix)]
pub(super) fn multiply([first, second, third, fourth]: &Matrix, right: &Matrix) -> Matrix {
    [
        terms(*first, right).map(paired),
        terms(*second, right).map(chained),
        terms(*third, right).map(chained),
        // 3 行だけは右の行列の値が命令の一つ目のオペランドになる (二つとも NaN なら右の NaN が残る)。
        transpose(*right).map(|column| paired(times(column, *fourth))),
    ]
}

/// 二つの列 `a`・`b` の小行列式 a0 × b1 - a1 × b0。
///
/// # 契約
/// - 後: a0 × b1 - a1 × b0 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 2], [Single; 2]) -> Single)]
fn minor([a0, a1]: [Single; 2], [b0, b1]: [Single; 2]) -> Single {
    a0 * b1 - a1 * b0
}

/// 行列式。0 行で展開し、余因子は列ごとに決まった順で足す。
///
/// # 契約
/// - 後: 行列式。答えのビットまで実機と同じ @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Matrix) -> Single)]
pub(super) fn determinant([[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]]: Matrix) -> Single {
    // 2 行と 3 行の小行列式。
    let (ij, ik, il) = (minor([i, j], [m, n]), minor([i, k], [m, o]), minor([i, l], [m, p]));
    // 1 列と 3 列の小行列式は、列を入れ替えた (符号の逆の) 形で求める。
    let (jk, lj, kl) = (minor([j, k], [n, o]), minor([l, j], [p, n]), p * k - o * l);
    let first = (f * kl + lj * g) + h * jk;
    let second = (h * ik - g * il) + e * kl;
    let third = (h * ij - e * lj) - f * il;
    let fourth = (e * jk - f * ik) + g * ij;
    (first * a + third * c) - (b * second + d * fourth)
}

/// 組ごとの積。
///
/// # 契約
/// - 後: 組ごとの積 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Four, Four) -> Four)]
fn times([a, b, c, d]: Four, [e, f, g, h]: Four) -> Four {
    [a * e, b * f, c * g, d * h]
}

/// 組ごとの和。
///
/// # 契約
/// - 後: 組ごとの和 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Four, Four) -> Four)]
fn plus([a, b, c, d]: Four, [e, f, g, h]: Four) -> Four {
    [a + e, b + f, c + g, d + h]
}

/// 組ごとの差。
///
/// # 契約
/// - 後: 組ごとの差 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Four, Four) -> Four)]
fn minus([a, b, c, d]: Four, [e, f, g, h]: Four) -> Four {
    [a - e, b - f, c - g, d - h]
}

/// 前の二つと後の二つを入れ替えた組。
///
/// # 契約
/// - 後: 前の二つと後の二つを入れ替えた組で、二度行うと元に戻る @kani(d3dx_lanes)
///
/// 篩型で絞らない: 並びはどの値でも (並べ替えるだけ)
#[flux_rs::spec(fn(Four) -> Four)]
pub(super) const fn halves([a, b, c, d]: Four) -> Four {
    [c, d, a, b]
}

/// 隣の二つずつを入れ替えた組。
///
/// # 契約
/// - 後: 隣の二つずつを入れ替えた組で、二度行うと元に戻る @kani(d3dx_lanes)
///
/// 篩型で絞らない: 並びはどの値でも (並べ替えるだけ)
#[flux_rs::spec(fn(Four) -> Four)]
pub(super) const fn neighbours([a, b, c, d]: Four) -> Four {
    [b, a, d, c]
}

/// 逆行列を求めた答え。
#[derive(Clone, Copy, Debug)]
pub(super) struct Inverse {
    /// 逆行列。行列式が 0 か NaN なら `None`。
    pub(super) matrix: Option<Matrix>,
    /// 行列式。逆行列が無くても、途中の全ての計算の旗を持つ。
    pub(super) determinant: Single,
}

/// 逆行列と行列式。
///
/// 余因子は Intel が公開した手順 (AP-928、Streaming SIMD Extensions - Inverse of 4x4 Matrix) の順で求め、行列式の逆数は
/// 近似を一回だけ直す。
///
/// # 契約
/// - 後: 逆行列と行列式。行列式が 0 か NaN なら逆行列は無い @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Matrix) -> Inverse)]
pub(super) fn inverse(matrix: Matrix) -> Inverse {
    let [row0, row1, row2, row3] = transpose(matrix);
    let (row1, row3) = (halves(row1), halves(row3));

    // 二つの行の積から、それを二つの行 (一つ目は `former`、二つ目は `latter`) に掛けた四つの組を作る。
    let spread = |product: Four, former: Four, latter: Four| {
        let first = neighbours(product);
        let second = halves(first);
        [times(former, first), times(latter, first), times(former, second), times(latter, second)]
    };

    let [a, b, c, d] = spread(times(row2, row3), row1, row0);
    let (minor0, minor1) = (minus(c, a), halves(minus(d, b)));

    let [a, b, c, d] = spread(times(row1, row2), row3, row0);
    let (minor0, minor3) = (minus(plus(a, minor0), c), halves(minus(d, b)));

    let row2 = halves(row2);
    let [a, b, c, d] = spread(times(halves(row1), row3), row2, row0);
    let (minor0, minor2) = (minus(plus(a, minor0), c), halves(minus(d, b)));

    let [a, b, c, d] = spread(times(row0, row1), row3, row2);
    let (minor2, minor3) = (minus(c, plus(a, minor2)), minus(minus(b, minor3), d));

    let [a, b, c, d] = spread(times(row0, row3), row2, row1);
    let (minor1, minor2) = (plus(c, minus(minor1, a)), minus(plus(b, minor2), d));

    let [a, b, c, d] = spread(times(row0, row2), row3, row1);
    let (minor1, minor3) = (minus(plus(a, minor1), c), plus(d, minus(minor3, b)));

    let along = times(row0, minor0);
    let sums = plus(halves(along), along);
    let [low, high, ..] = sums;
    let determinant = high + low;
    let (order, compared) = determinant.order(determinant.like(0));
    let minors = [minor0, minor1, minor2, minor3];
    let raised = minors.iter().fold(compared.with(Raised::of(&sums)), |raised, minor| raised.with(Raised::of(minor)));
    let determinant = determinant.after(raised);
    if !matches!(order, Some(Ordering::Less | Ordering::Greater)) {
        return Inverse { matrix: None, determinant };
    }
    let near = determinant.reciprocal();
    let scale = (near + near) - (near * near) * determinant;
    Inverse { matrix: Some(minors.map(|minor| minor.map(|value| value * scale))), determinant }
}
