//! ブラシ。

use sake_save::Save;

use crate::colorref::ColorRef;
use crate::dc::Hgdi;

/// ブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Brush {
    /// 一色。
    #[save(1)]
    Solid(#[save(1)] ColorRef),
    /// 何も塗らない (NULL_BRUSH)。
    #[save(2)]
    Hollow,
    /// 網かけ (CreateHatchBrush)。形は 0..=5 (HS_HORIZONTAL..HS_DIAGCROSS)。
    #[save(3)]
    Hatch(#[save(1)] ColorRef, #[save(2)] u32),
    /// ビットマップの模様 (CreatePatternBrush など)。模様はこのハンドルで引く。
    #[save(4)]
    Tile(#[save(1)] Hgdi),
}
