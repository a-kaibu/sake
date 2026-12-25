//! 回転の行列と四元数、二次元の変換。

use crate::win::float::{Angle, Floats, Single, Wide};
use super::matrix::{Matrix, after, identity, multiply, scaling, transpose};
use super::vector::normalize3;

/// 0.5。
const HALF: u32 = 0x3F00_0000;
/// 2 / π。
const QUADRANTS_PER_RADIAN: u32 = 0x3F22_F983;
/// 2^23。足して引くと整数へ丸まり、足した値のビットの下位に整数が現れる。
const TWO_TO_23: u32 = 0x4B00_0000;
/// π / 2 を、整数を掛けても丸めの出ない短い数に分けたもの (大きい順)。
const QUARTER_TURN: [u32; 4] = [0x3FC9_0000, 0x39FD_A000, 0x33A2_2000, 0x2C34_611A];
/// sin の多項式の係数 (次数の高い順、最後の 1 まで)。
const SINE: [u32; 4] = [0xB94C_A1F0, 0x3C08_839D, 0xBE2A_AAA3, 0x3F80_0000];
/// cos の多項式の係数 (次数の高い順、最後の 1 まで)。
const COSINE: [u32; 5] = [0x37CC_F5CE, 0xBAB6_061A, 0x3D2A_AAA5, 0xBF00_0000, 0x3F80_0000];

/// 単精度へ丸めた sin と cos (FSINCOS)。`order` は、一つの関数の中で何番目に回す角か。
///
/// # 契約
/// - 後: 単精度へ丸めた sin と cos。範囲の外の角は、`order` の一つを積み残しに数える @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Single, Angle) -> (Single, Single))]
pub(super) fn sin_cos(angle: Single, order: Angle) -> (Single, Single) {
    let (sin, cos) = angle.wide().sin_cos(order);
    let cos = cos.single();
    (sin.single(), cos)
}

/// 半分の角の sin と cos の近似: 象限へ簡約してから多項式で求める。角が大きすぎると値は意味を失うが、実機も同じ手順で
/// 同じ値になる。
///
/// # 契約
/// - 後: 半分の角の sin と cos の近似で、答えのビットまで実機と同じ @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Single) -> (Single, Single))]
fn half_angle(angle: Single) -> (Single, Single) {
    let half = angle * angle.like(HALF);
    let size = half.abs();
    let shifted = size * size.like(QUADRANTS_PER_RADIAN) + size.like(TWO_TO_23);
    let turns = shifted - size.like(TWO_TO_23);
    let rest = QUARTER_TURN.iter().fold(size, |rest, part| rest - turns * size.like(*part));
    let square = rest * rest;
    let sin = horner(square, SINE) * rest;
    let cos = horner(square, COSINE);
    let quadrant = shifted.bits();
    let (sin, cos) = if quadrant & 1 == 0 { (sin, cos) } else { (cos, sin) };
    let (lower, left) = (quadrant & 2 != 0, quadrant.wrapping_add(1) & 2 != 0);
    (sin.negated_if(lower != half.negative()), cos.negated_if(left))
}

/// 多項式の値 (係数は次数の高い順)。
///
/// # 契約
/// - 後: 最も高い次数の係数から順に求めた多項式の値 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Single, [u32; N]) -> Single)]
fn horner<const N: usize>(at: Single, coefficients: [u32; N]) -> Single {
    let mut each = coefficients.iter();
    let first = at.like(each.next().copied().unwrap_or(0));
    each.fold(first, |value, coefficient| value * at + at.like(*coefficient))
}

/// x 軸の回りの回転。
///
/// # 契約
/// - 後: x 軸の回りの回転の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Single) -> Matrix)]
pub(super) fn rotation_x(floats: Floats, angle: Single) -> Matrix {
    let (sin, cos) = sin_cos(angle, Angle::First);
    let (o, i) = (floats.zero(), floats.one());
    [[i, o, o, o], [o, cos, sin, o], [o, -sin, cos, o], [o, o, o, i]]
}

/// y 軸の回りの回転。
///
/// # 契約
/// - 後: y 軸の回りの回転の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Single) -> Matrix)]
pub(super) fn rotation_y(floats: Floats, angle: Single) -> Matrix {
    let (sin, cos) = sin_cos(angle, Angle::First);
    let (o, i) = (floats.zero(), floats.one());
    [[cos, o, -sin, o], [o, i, o, o], [sin, o, cos, o], [o, o, o, i]]
}

/// z 軸の回りの回転。
///
/// # 契約
/// - 後: z 軸の回りの回転の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Single, Angle) -> Matrix)]
pub(super) fn rotation_z(floats: Floats, angle: Single, order: Angle) -> Matrix {
    let (sin, cos) = sin_cos(angle, order);
    let (o, i) = (floats.zero(), floats.one());
    [[cos, sin, o, o], [-sin, cos, o, o], [o, o, i, o], [o, o, o, i]]
}

/// 軸 `axis` の回りの回転。
///
/// # 契約
/// - 後: 軸の回りの回転の行列。軸の長さは 1 にしてから使う @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, [Single; 3], Single) -> Matrix)]
pub(super) fn rotation_axis(floats: Floats, axis: [Single; 3], angle: Single) -> Matrix {
    let (sin, cos) = sin_cos(angle, Angle::First);
    let (sin, cos) = (sin.wide(), cos.wide());
    let rest = (floats.one().wide() - cos).stored();
    let [x, y, z] = normalize3(floats, axis).map(Single::wide);
    let along = |a: Wide| ((a * a) * rest + cos).single();
    let across = |a: Wide, b: Wide| ((a * b) * rest).stored();
    let (xy, xz, yz) = (across(x, y), across(x, z), across(y, z));
    let (sx, sy, sz) = (x * sin, y * sin, z * sin);
    let (o, i) = (floats.zero(), floats.one());
    [
        [along(x), (xy + sz).single(), (xz - sy).single(), o],
        [(xy - sz).single(), along(y), (yz + sx).single(), o],
        [(xz + sy).single(), (yz - sx).single(), along(z), o],
        [o, o, o, i],
    ]
}

/// 四元数の回転の行列。
///
/// # 契約
/// - 後: 四元数の回転の行列。四元数の長さは 1 にしない @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, [Single; 4]) -> Matrix)]
pub(super) fn rotation_quaternion(floats: Floats, quaternion: [Single; 4]) -> Matrix {
    let [x, y, z, w] = quaternion.map(Single::wide);
    let (x2, y2, z2) = ((x + x).stored(), (y + y).stored(), (z + z).stored());
    let (xx, yy, zz) = ((x2 * x).stored(), (y2 * y).stored(), (z2 * z).stored());
    let (xy, xz, yz) = ((y2 * x).stored(), (z2 * x).stored(), (z2 * y).stored());
    let (wx, wy, wz) = ((x2 * w).stored(), (y2 * w).stored(), (z2 * w).stored());
    let one = floats.one().wide();
    let (o, i) = (floats.zero(), floats.one());
    [
        [((one - yy) - zz).single(), (xy + wz).single(), (xz - wy).single(), o],
        [(xy - wz).single(), ((one - xx) - zz).single(), (yz + wx).single(), o],
        [(xz + wy).single(), (yz - wx).single(), ((one - xx) - yy).single(), o],
        [o, o, o, i],
    ]
}

/// 軸 `axis` の回りの回転の四元数。
///
/// # 契約
/// - 後: 軸の回りの回転の四元数。軸の長さは 1 にしてから使う @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, [Single; 3], Single) -> [Single; 4])]
pub(super) fn quaternion_axis(floats: Floats, axis: [Single; 3], angle: Single) -> [Single; 4] {
    let half = angle.wide() * floats.single(HALF).wide();
    let (sin, cos) = half.sin_cos(Angle::First);
    let cos = cos.single();
    let sin = sin.single();
    let [x, y, z] = normalize3(floats, axis).map(|value| (value.wide() * sin.wide()).single());
    [x, y, z, cos]
}

/// 偏揺れ `yaw` (y 軸)・縦揺れ `pitch` (x 軸)・横揺れ `roll` (z 軸) の四元数。
///
/// # 契約
/// - 後: 横揺れ・縦揺れ・偏揺れの順に回す四元数 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Single, Single, Single) -> [Single; 4])]
pub(super) fn quaternion_yaw_pitch_roll(yaw: Single, pitch: Single, roll: Single) -> [Single; 4] {
    let ((sy, cy), (sp, cp), (sr, cr)) = (half_angle(yaw), half_angle(pitch), half_angle(roll));
    [
        (sy * sr) * cp + (cy * cr) * sp,
        -((cy * sr) * sp) + (sy * cr) * cp,
        -((sy * cr) * sp) + (cy * sr) * cp,
        (sy * sr) * sp + (cy * cr) * cp,
    ]
}

/// 四元数の積 (`first` の後に `second` を回す)。
///
/// # 契約
/// - 後: 四元数の積 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 4], [Single; 4]) -> [Single; 4])]
pub(super) fn quaternion_multiply([x1, y1, z1, w1]: [Single; 4], [x2, y2, z2, w2]: [Single; 4]) -> [Single; 4] {
    [
        ((w2 * x1 + x2 * w1) + y2 * z1) + -z2 * y1,
        ((w2 * y1 + -x2 * z1) + y2 * w1) + z2 * x1,
        ((w2 * z1 + x2 * y1) + -y2 * x1) + z2 * w1,
        ((w2 * w1 + -x2 * x1) + -y2 * y1) + -z2 * z1,
    ]
}

/// 四元数の逆。
///
/// # 契約
/// - 後: 共役を長さの二乗で割った四元数 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 4]) -> [Single; 4])]
pub(super) fn quaternion_inverse([x, y, z, w]: [Single; 4]) -> [Single; 4] {
    let square = (z * z + x * x) + (w * w + y * y);
    let near = square.reciprocal();
    let scale = (near + near) - (near * square) * near;
    [-x, -y, -z, w].map(|value| scale * value)
}

/// x87 の演算の相手の置き場所。相手が SNaN か非正規化数のときの答えと旗が違う。
#[derive(Clone, Copy, Debug)]
enum Operand {
    /// 登録に読んでから計算する。
    Register(Single),
    /// メモリから直に計算する。
    Memory(Single),
}

impl Operand {
    /// `from` にこの値を足した値。
    ///
    /// # 契約
    /// - 後: 和。NaN と旗は相手の置き場所のとおり @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
    #[flux_rs::spec(fn(Operand, Single) -> Single)]
    fn added(self, from: Single) -> Single {
        match self {
            Operand::Register(value) => (from.wide() + value.wide()).single(),
            Operand::Memory(value) => (from.wide() + value).single(),
        }
    }

    /// `from` からこの値を引いた値。
    ///
    /// # 契約
    /// - 後: 差。NaN と旗は相手の置き場所のとおり @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
    #[flux_rs::spec(fn(Operand, Single) -> Single)]
    fn taken(self, from: Single) -> Single {
        match self {
            Operand::Register(value) => (from.wide() - value.wide()).single(),
            Operand::Memory(value) => (from.wide() - value).single(),
        }
    }
}

/// 行列の平行移動の行へ (`x`、`y`) を足す。
///
/// # 契約
/// - 後: 3 行の前の二つだけに足した行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Matrix, [Operand; 2]) -> Matrix)]
fn moved([first, second, third, [tx, ty, tz, tw]]: Matrix, [x, y]: [Operand; 2]) -> Matrix {
    [first, second, third, [x.added(tx), y.added(ty), tz, tw]]
}

/// 行列の平行移動の行から (`x`、`y`) を引く。
///
/// # 契約
/// - 後: 3 行の前の二つだけから引いた行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Matrix, [Operand; 2]) -> Matrix)]
fn moved_back([first, second, third, [tx, ty, tz, tw]]: Matrix, [x, y]: [Operand; 2]) -> Matrix {
    [first, second, third, [x.taken(tx), y.taken(ty), tz, tw]]
}

/// 二次元の拡大: 中心と、拡大の向きの角と、軸ごとの倍率。
pub(super) struct Stretch {
    /// 中心。
    pub(super) center: Option<[Single; 2]>,
    /// 拡大の軸の角。
    pub(super) angle: Single,
    /// 倍率。
    pub(super) scale: [Single; 2],
}

/// 二次元の拡大の行列。
///
/// # 契約
/// - 後: 中心を動かさずに、傾けた軸に沿って拡大する行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, &Stretch) -> Matrix)]
pub(super) fn stretched(floats: Floats, stretch: &Stretch) -> Matrix {
    let [x, y] = stretch.scale;
    let scale = scaling(floats, x, y, floats.one());
    let (upright, raised) = stretch.angle.is_zero();
    let matrix = if upright {
        stretch.center.map_or(scale, |[center_x, center_y]| {
            let [first, second, third, [_, _, tz, tw]] = scale;
            // 中心を動かさない平行移動 (1 - 倍率) × 中心。x の中心は登録に読んでから、y の中心はメモリから直に掛ける。
            let rest = |scale: Single| floats.one().wide() - scale;
            [first, second, third, [(rest(x) * center_x.wide()).single(), (rest(y) * center_y).single(), tz, tw]]
        })
    } else {
        let axes = rotation_z(floats, stretch.angle, Angle::First);
        let back = transpose(axes);
        match stretch.center {
            Some(center) => {
                let turned = multiply(&moved_back(identity(floats), center.map(Operand::Register)), &back);
                let [x, y] = center;
                moved(multiply(&multiply(&turned, &scale), &axes), [Operand::Register(x), Operand::Memory(y)])
            }
            None => multiply(&multiply(&back, &scale), &axes),
        }
    };
    after(matrix, raised)
}

/// 二次元の変換の後半: 回転と平行移動。
pub(super) struct Turn {
    /// 回転の中心。
    pub(super) center: Option<[Single; 2]>,
    /// 回転の角。
    pub(super) angle: Single,
    /// 平行移動。
    pub(super) shift: Option<[Single; 2]>,
}

/// 二次元の変換の関数。中心と平行移動を足し引きする命令の形が違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Planar {
    /// D3DXMatrixTransformation2D。
    Full,
    /// D3DXMatrixAffineTransformation2D。
    Affine,
}

/// 行列 `matrix` の後に `turn` を続ける。角が 0 なら回さない (中心の足し引きもしない)。
///
/// # 契約
/// - 後: `matrix` の後に、中心の回りの回転と平行移動を続けた行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Matrix, &Turn, Planar) -> Matrix)]
pub(super) fn turned(floats: Floats, matrix: Matrix, turn: &Turn, planar: Planar) -> Matrix {
    // Full の形で、登録に読む成分 (x、y)。Affine はどれも登録に読む。
    let shape = |[x, y]: [Single; 2], [loaded_x, loaded_y]: [bool; 2]| {
        let place = |value: Single, loaded: bool| if loaded || planar == Planar::Affine { Operand::Register(value) } else { Operand::Memory(value) };
        [place(x, loaded_x), place(y, loaded_y)]
    };
    let (upright, raised) = turn.angle.is_zero();
    let matrix = after(matrix, raised);
    let matrix = if upright {
        matrix
    } else {
        let before = turn.center.map_or(matrix, |center| moved_back(matrix, shape(center, [false, false])));
        let round = multiply(&before, &rotation_z(floats, turn.angle, Angle::Second));
        turn.center.map_or(round, |center| moved(round, shape(center, [true, false])))
    };
    turn.shift.map_or(matrix, |shift| moved(matrix, shape(shift, [false, true])))
}
