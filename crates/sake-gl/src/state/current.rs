//! 今の値 (GL_CURRENT_BIT)。

use sake_save::Save;
use super::{TEXTURE0, TEXTURE1};
use crate::raster::Raster;

/// 今の値 (GL_CURRENT_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Current {
    /// 色。
    pub color: [f32; 4],
    /// 色の番号。
    pub index: f32,
    /// 法線。
    pub normal: [f32; 3],
    /// テクスチャの座標。
    pub coords: [f32; 4],
    /// 辺の印 (glEdgeFlag のバイトのまま。0 でなければ辺)。
    pub edge: u8,
    /// ラスタの位置。
    pub raster: Raster,
    /// 単位 1 のテクスチャの座標 ([`Current::coords`] は単位 0)。
    pub second: [f32; 4],
    /// 汎用の頂点属性の値 (glVertexAttrib)。
    pub generic: Generic,
}

/// 汎用の頂点属性の数 (GL_MAX_VERTEX_ATTRIBS)。
pub const MOST_ATTRIBUTES: u32 = 16;

/// すべての汎用の頂点属性の値。番号の順。
pub type Generic = [[f32; 4]; 16];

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
