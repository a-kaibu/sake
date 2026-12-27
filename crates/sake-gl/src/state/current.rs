//! 今の値 (GL_CURRENT_BIT)。

use sake_save::Save;
use super::{TEXTURE0, TEXTURE1};
use crate::raster::Raster;

/// 今の値 (GL_CURRENT_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Current {
    /// 色。
    #[save(1)]
    pub color: [f32; 4],
    /// 色の番号。
    #[save(2)]
    pub index: f32,
    /// 法線。
    #[save(3)]
    pub normal: [f32; 3],
    /// テクスチャの座標。
    #[save(4)]
    pub coords: [f32; 4],
    /// 辺の印 (glEdgeFlag のバイトのまま。0 でなければ辺)。
    #[save(5)]
    pub edge: u8,
    /// ラスタの位置。
    #[save(6)]
    pub raster: Raster,
    /// 単位 1 のテクスチャの座標 ([`Current::coords`] は単位 0)。
    #[save(7, absent = FIRST_COORDS)]
    pub second: [f32; 4],
}

impl Current {
    /// 単位の語 `unit` のテクスチャの座標を置く。単位の外の語は何もしない (実機は誤りを立てない)。
    pub(crate) const fn set_unit_coords(&mut self, unit: u32, coords: [f32; 4]) {
        match unit {
            TEXTURE0 => self.coords = coords,
            TEXTURE1 => self.second = coords,
            _ => {}
        }
    }
}

/// テクスチャの座標の初めの値。
pub const FIRST_COORDS: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
