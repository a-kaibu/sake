//! 面を消す関数と、面の中で写す関数の行 (中身は [`sake_gl::render`])。

use sake_gl::order::Order;

use sake::win::api::{Api, api};
use sake::win::args::{Coord, Extent, GlBits, GlEnum};

use super::commands::Do;

/// 面を消す関数と、面の中で写す関数。
pub static APIS: [Api; 3] = [
    api!(Opengl32, "glAccum", Do(|(GlEnum(operation), value): (GlEnum, f32)| Order::Accum(operation, value))),
    api!(Opengl32, "glClear", Do(|(GlBits(bits),): (GlBits,)| Order::Clear(bits))),
    api!(Opengl32, "glCopyPixels", Do(|(Coord(x), Coord(y), Extent(width), Extent(height), GlEnum(source)): (Coord, Coord, Extent, Extent, GlEnum)| Order::CopyPixels([x, y, width, height], source))),
];
