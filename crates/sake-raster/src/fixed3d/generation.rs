//! 画素の丸めと切り取りが違う Direct3D の世代 (同じ Windows の CI の機械で、世代ごとに測った)。

use super::stage::Chain;
use crate::single::floor_i32;

/// Direct3D の世代。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    /// Direct3D 8・9。変換した頂点の三角形は描く先の端で切り (D3D8.CLIP.NDC)、色は遠近の逆数で割り、線形の標本の端数は切り捨てる。
    Eight,
    /// Direct3D 7 の HAL の装置 (d3d7haltri.golden・d3d7halcopy.golden)。変換した頂点の三角形は端の外の余白 (±8192 画素) まで切らずに
    /// 描き、色は補間した逆数の逆数を掛け、線形の標本の座標は 1/65536 テクセルへ丸めてから端数を切り捨てる。初めの段の CURRENT は
    /// 頂点の色そのもので、0 から 1 で止めず、補間で 1 をわずかに超えた分も演算に入る (d3d7haltri.golden の tex-mirror の (8, 0))。
    Seven,
}

/// 線形の混ぜの、1 テクセルの分け方。
pub(super) const STEPS: i32 = 32;

/// 線形の標本の座標 `at` (テクセルの単位) の、前のテクセルの番号と、次のテクセルの重み ([`STEPS`] が全て)。
///
/// # 契約
/// - 後: 0.5 を引いて切り捨てた番号と、その端数を 1/[`STEPS`] へ切り捨てた値。Direct3D 8 は引き算を単精度でし、Direct3D 7 は先に 1/65536 テクセルへ丸める @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8volume::the_default_host_matches_windows) @test(sake::guests d3d7halcopy::the_default_host_matches_windows)
pub(super) fn step(at: f64, generation: Generation) -> (i32, i32) {
    if generation == Generation::Seven {
        const FINE: i32 = 2048;
        let fixed = floor_i32(((at - 0.5) * f64::from(STEPS * FINE)).round_ties_even());
        return (fixed.div_euclid(STEPS * FINE), fixed.rem_euclid(STEPS * FINE) / FINE);
    }
    let at = f64::from(crate::single::narrow(at) - 0.5);
    let whole = at.floor();
    (floor_i32(whole), floor_i32((at - whole) * f64::from(STEPS)))
}

impl Chain<'_> {
    /// 世代 `generation` の手順。
    ///
    /// # 契約
    /// - 後: Direct3D 7 は初めの段の CURRENT を止めない @test(sake::guests d3d7haltri::the_default_host_matches_windows)
    pub(super) fn of(mut self, generation: Generation) -> Self {
        if generation == Generation::Seven {
            self.bounded_from = self.bounded_from.max(1);
        }
        self
    }
}
