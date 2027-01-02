//! 今の値 (GL_CURRENT_BIT)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::{UNITS, coordinate_unit};
use crate::raster::Raster;

/// 今の値 (GL_CURRENT_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Current {
    /// 色。
    pub color: [f32; 4],
    /// 描いた後で、[`Current::color`] を成分の倍率を往復させた値にする時が来ていないか。
    pub drawn: bool,
    /// 色の番号。
    pub index: f32,
    /// 法線。
    pub normal: [f32; 3],
    /// 単位ごとのテクスチャの座標。
    pub coords: [[f32; 4]; UNITS],
    /// 辺の印 (glEdgeFlag のバイトのまま。0 でなければ辺)。
    pub edge: u8,
    /// ラスタの位置。
    pub raster: Raster,
    /// 汎用の頂点属性の値 (glVertexAttrib)。
    pub generic: Generic,
}

/// 汎用の頂点属性の数 (GL_MAX_VERTEX_ATTRIBS)。
pub const MOST_ATTRIBUTES: u32 = 16;

/// すべての汎用の頂点属性の値。番号の順。
pub type Generic = [[f32; 4]; 16];

impl Current {
    /// 単位の語 `unit` のテクスチャの座標を置く。単位の外の語は何もしない (実機は誤りを立てない)。
    pub(crate) fn set_unit_coords(&mut self, unit: u32, coords: [f32; 4]) {
        if let Some(unit) = coordinate_unit(unit)
            && let Some(slot) = self.coords.get_mut(unit)
        {
            *slot = coords;
        }
    }
}

/// 単位ごとの座標 `all` の、単位 `unit` のもの。
///
/// # 契約
/// - 後: 持たない単位は初めの座標 @test(sake-gl state::random::coords_are_read_by_unit)
#[must_use]
pub fn unit_coords(all: &[[f32; 4]; UNITS], unit: usize) -> [f32; 4] {
    all.get(unit).copied().absent(Absent::PastEnd, FIRST_COORDS)
}

/// テクスチャの座標の初めの値。
pub const FIRST_COORDS: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
