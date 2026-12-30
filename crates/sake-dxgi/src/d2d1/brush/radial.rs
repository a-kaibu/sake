//! 円形グラデーションのブラシの生成と、値の読み書き。塗る色の計算は [`sake_vector::ramp::Ramp::radial`]。

use sake_save::Save;
use sake_vector::brush::Look;
use sake_vector::real::Real;


/// 円形グラデーションのブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::d2d1) struct RadialBrush {
    /// 濃さと変換。
    pub(in crate::d2d1) look: Look,
    /// 中心。
    pub(in crate::d2d1) center: [Real; 2],
    /// 中心から原点へのずれ。
    pub(in crate::d2d1) offset: [Real; 2],
    /// 横と縦の半径。
    pub(in crate::d2d1) radius: [Real; 2],
    /// 色の並びのポインタ。
    pub(in crate::d2d1) stops: u32,
}
