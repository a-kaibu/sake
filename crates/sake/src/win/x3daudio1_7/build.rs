//! DLL の作りの違い: 途中の値を x87 の登録に置くか、SSE2 で単精度へ丸めるか。

use core::cmp::Ordering;

use sake_cpu::f80::Function;

use crate::win::float::x87::HugeAngle;
use crate::win::float::{Raised, Single, Wide};

use super::layout::QUARTER;
use super::scene::Vector;

/// 0.5。
pub(super) const HALF: u32 = 0x3F00_0000;

/// DLL の作り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Build {
    /// x3daudio1_7.dll: 内積と三角関数は x87 の登録の精度のまま続け、書くときに丸める。
    X87,
    /// xaudio2_8.dll・xaudio2_9.dll: 内積は単精度、三角関数は C のランタイムの倍精度。
    Sse2,
}

/// 円錐の中の向きの位置。
#[derive(Clone, Copy, Debug)]
pub(super) enum Opening {
    /// 内側の角の中。
    Inner,
    /// 外側の角の外。
    Outer,
    /// 二つの間。内側から外側への割合。
    Between(Single),
}

/// 単精度の内積。
///
/// # 契約
/// - 後: y・x・z の順に足した、演算ごとに丸めた和 @test(sake::guests x3dplace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Vector, Vector) -> Single)]
pub(super) fn dot([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Single {
    ay * by + ax * bx + az * bz
}

/// x87 の登録の上の内積。
///
/// # 契約
/// - 後: z・y・x の順に足した、登録の精度の和 @test(sake::guests x3dplace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Vector, Vector) -> Wide)]
fn wide_dot([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Wide {
    az.wide() * bz + ay.wide() * by + ax.wide() * bx
}

impl Build {
    /// ベクトル `v` の長さ。
    ///
    /// # 契約
    /// - 後: 単精度へ丸めた長さ @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Build, Vector) -> Single)]
    pub(super) fn length(self, v: Vector) -> Single {
        match self {
            Build::X87 => {
                let [x, y, z] = v.map(Single::wide);
                (z * z + y * y + x * x).root().single()
            }
            Build::Sse2 => {
                let [x, y, z] = v.map(Single::double);
                (y * y + x * x + z * z).root().single()
            }
        }
    }

    /// ベクトル `v` の、向き `axis` の成分を長さ `length` で割った値。
    ///
    /// # 契約
    /// - 後: 単精度へ丸めた値 @test(sake::guests x3dscene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Build, Vector, Vector, Single) -> Single)]
    pub(super) fn share(self, v: Vector, axis: Vector, length: Single) -> Single {
        match self {
            Build::X87 => (wide_dot(v, axis) / length).single(),
            Build::Sse2 => dot(v, axis) / length,
        }
    }

    /// 単精度の角 `angle` の三角関数 `function`。
    ///
    /// # 契約
    /// - 拒む: 命令か関数の範囲の外の角なら [`HugeAngle`]
    /// - 後: 単精度へ丸めた値 @test(sake::guests x3dscene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 角はどの値でも (範囲の外は拒む)
    #[flux_rs::spec(fn(Build, Single, Function) -> Result<Single, HugeAngle>)]
    pub(super) fn trig(self, angle: Single, function: Function) -> Result<Single, HugeAngle> {
        Ok(match self {
            Build::X87 => angle.wide().trig(function)?.single(),
            Build::Sse2 => angle.double().trig(function)?.single(),
        })
    }

    /// 方向 `toward` (長さ `length`) が、向き `axis` で開きの角が `inner` と `outer` の円錐のどこにあるかと、比べるまでに起きた旗。
    ///
    /// # 契約
    /// - 拒む: 範囲の外の角なら [`HugeAngle`]
    /// - 後: 余弦で比べた位置。間では余弦の割合 @test(sake::guests x3dscene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 角はどの値でも (範囲の外は拒む)
    #[flux_rs::spec(fn(Build, (Vector, Single), Vector, (Single, Single)) -> Result<(Opening, Raised), HugeAngle>)]
    pub(super) fn opening(self, (toward, length): (Vector, Single), axis: Vector, (inner, outer): (Single, Single)) -> Result<(Opening, Raised), HugeAngle> {
        let reached = |order: Option<Ordering>| matches!(order, Some(Ordering::Greater | Ordering::Equal));
        let half = inner.like(HALF);
        let between = |facing: Single, near: Single, far: Single| Opening::Between((facing - near) / (far - near));
        match self {
            Build::X87 => {
                let facing = wide_dot(toward, axis) / length;
                let near = (inner.wide() * half.wide()).trig(Function::Cos)?;
                let (order, seen) = facing.order(near);
                if reached(order) {
                    return Ok((Opening::Inner, seen));
                }
                let far = (half.wide() * outer).trig(Function::Cos)?;
                let (order, more) = far.order(facing);
                let seen = seen.with(more);
                Ok((if reached(order) { Opening::Outer } else { between(facing.single(), near.single(), far.single()) }, seen))
            }
            Build::Sse2 => {
                let facing = dot(toward, axis) / length;
                let near = self.trig(inner * half, Function::Cos)?;
                let (order, seen) = facing.order(near);
                if reached(order) {
                    return Ok((Opening::Inner, seen));
                }
                let far = self.trig(outer * half, Function::Cos)?;
                let (order, more) = far.order(facing);
                let seen = seen.with(more);
                Ok((if reached(order) { Opening::Outer } else { between(facing, near, far) }, seen))
            }
        }
    }

    /// 二つの話者までの角 `left` と `right` の、右への傾き tan(左/(左+右)·π/2)。
    ///
    /// # 契約
    /// - 拒む: 範囲の外の角なら [`HugeAngle`]
    /// - 後: 単精度へ丸めた傾き @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 角はどの値でも (範囲の外は拒む)
    #[flux_rs::spec(fn(Build, Single, Single) -> Result<Single, HugeAngle>)]
    pub(super) fn slope(self, left: Single, right: Single) -> Result<Single, HugeAngle> {
        let quarter = left.like(QUARTER);
        match self {
            Build::X87 => {
                let (quarter, left) = (quarter.wide(), left.wide());
                Ok((quarter * left / (left + right.wide())).trig(Function::Tan)?.single())
            }
            Build::Sse2 => self.trig(left * quarter / (right + left), Function::Tan),
        }
    }
}
