//! ブラシ (単色と線形グラデーション) と色の並び (ID2D1GradientStopCollection) の状態と方法。
//!
//! 値はどれも確かめずにそのまま持つ (guest/d2dbrush.golden)。

use sake_save::Save;
use sake_vector::real::Real;
pub(super) use sake_vector::brush::Look;

pub(in crate::d2d1) mod radial;
pub(in crate::d2d1) mod bitmap;
pub(super) mod stops;
pub(super) mod view;
pub(super) use stops::{Stops, stops, create_gradient_stop_collection};

/// 単色のブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Solid {
    /// 濃さと変換。
    pub(super) look: Look,
    /// 赤、緑、青、透け。
    pub(super) color: [Real; 4],
}

/// 線形グラデーションのブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Linear {
    /// 濃さと変換。
    pub(super) look: Look,
    /// 始めの点。
    pub(super) start: [Real; 2],
    /// 終わりの点。
    pub(super) end: [Real; 2],
    /// 色の並びのポインタ。
    pub(super) stops: u32,
}
