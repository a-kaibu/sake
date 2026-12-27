//! ブラシ。

use sake_save::Save;

use crate::colorref::ColorRef;
use crate::dc::Hgdi;

/// ブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Brush {
    /// 一色。
    Solid(ColorRef),
    /// 何も塗らない (NULL_BRUSH)。
    Hollow,
    /// 網かけ (CreateHatchBrush)。形は 0..=5 (HS_HORIZONTAL..HS_DIAGCROSS)。
    Hatch(ColorRef, u32),
    /// ビットマップの模様 (CreatePatternBrush など)。模様はこのハンドルで引く。
    Tile(Hgdi),
}
