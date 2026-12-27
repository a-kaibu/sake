//! 平面の中で伸ばし、回し、動かす行列。

use super::*;

/// x87 の演算の相手の置き場所。相手が SNaN か非正規化数のときの答えと旗が違う。
#[derive(Clone, Copy, Debug)]
pub(super) enum Operand {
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
    pub(super) fn added(self, from: Single) -> Single {
        match self {
            Operand::Register(value) => (from.wide() + value.wide()).single(),
            Operand::Memory(value) => (from.wide() + value).single(),
        }
    }

    /// `from` からこの値を引いた値。
    ///
    /// # 契約
    /// - 後: 差。NaN と旗は相手の置き場所のとおり @test(sake::guests dxmath::the_default_host_matches_windows)
    pub(super) fn taken(self, from: Single) -> Single {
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
pub(super) fn moved([first, second, third, [tx, ty, tz, tw]]: Matrix, [x, y]: [Operand; 2]) -> Matrix {
    [first, second, third, [x.added(tx), y.added(ty), tz, tw]]
}

/// 行列の平行移動の行から (`x`、`y`) を引く。
///
/// # 契約
/// - 後: 3 行の前の二つだけから引いた行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub(super) fn moved_back([first, second, third, [tx, ty, tz, tw]]: Matrix, [x, y]: [Operand; 2]) -> Matrix {
    [first, second, third, [x.taken(tx), y.taken(ty), tz, tw]]
}

/// 二次元の拡大: 中心と、拡大の向きの角と、軸ごとの倍率。
pub struct Stretch {
    /// 中心。
    pub center: Option<[Single; 2]>,
    /// 拡大の軸の角。
    pub angle: Single,
    /// 倍率。
    pub scale: [Single; 2],
}

/// 二次元の拡大の行列。
///
/// # 契約
/// - 後: 中心を動かさずに、傾けた軸に沿って拡大する行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn stretched(floats: Floats, stretch: &Stretch) -> Matrix {
    let [x, y] = stretch.scale;
    let scale = scaling(floats, x, y, floats.one());
    let (upright, raised) = stretch.angle.is_zero();
    let matrix = if upright {
        stretch.center.map(|[center_x, center_y]| {
            let [first, second, third, [_, _, tz, tw]] = scale;
            // 中心を動かさない平行移動 (1 - 倍率) × 中心。x の中心は登録に読んでから、y の中心はメモリから直に掛ける。
            let rest = |scale: Single| floats.one().wide() - scale;
            [first, second, third, [(rest(x) * center_x.wide()).single(), (rest(y) * center_y).single(), tz, tw]]
        })
        .absent(Absent::Omitted, scale)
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
pub struct Turn {
    /// 回転の中心。
    pub center: Option<[Single; 2]>,
    /// 回転の角。
    pub angle: Single,
    /// 平行移動。
    pub shift: Option<[Single; 2]>,
}

/// 二次元の変換の関数。中心と平行移動を足し引きする命令の形が違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Planar {
    /// D3DXMatrixTransformation2D。
    Full,
    /// D3DXMatrixAffineTransformation2D。
    Affine,
}

/// 行列 `matrix` の後に `turn` を続ける。角が 0 なら回さない (中心の足し引きもしない)。
///
/// # 契約
/// - 後: `matrix` の後に、中心の回りの回転と平行移動を続けた行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn turned(floats: Floats, matrix: Matrix, turn: &Turn, planar: Planar) -> Matrix {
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
        let before = turn.center.map(|center| moved_back(matrix, shape(center, [false, false]))).absent(Absent::Omitted, matrix);
        let round = multiply(&before, &rotation_z(floats, turn.angle, Angle::Second));
        turn.center.map(|center| moved(round, shape(center, [true, false]))).absent(Absent::Omitted, round)
    };
    turn.shift.map(|shift| moved(matrix, shape(shift, [false, true]))).absent(Absent::Omitted, matrix)
}
