//! 面の付け外しの形を、面の状態から読む。つなぎの記録は [`sake_ddraw_core::attach`]。

use sake_ddraw_core::attach::Shape;

use super::*;

/// 面 `surface` の種類と大きさ。
pub(in crate::ddraw) const fn shape_of(surface: &Surface) -> Shape {
    Shape { texture: surface.is(DDSCAPS_TEXTURE), depth: surface.is(DDSCAPS_ZBUFFER), size: (surface.plane.width(), surface.plane.height()) }
}
