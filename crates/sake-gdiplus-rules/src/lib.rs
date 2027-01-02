//! GDI+ の位置と寸法の計算。値を受けて値を返すだけで、ゲストの状態もメモリも知らないので、`sake` を作らずに試験できる。
//!
//! 長さは単精度の [`Real`](sake_vector::real::Real) のままで、丸めと式の順序は Windows の実機で測ったもの (docs/measured/gdiplus.md)。

#[cfg(flux)]
extern crate flux_core;

pub mod arithmetic;
pub mod attributes;
pub mod blend;
pub mod bounds;
pub mod brush;
pub mod cap;
pub mod clip;
pub mod frames;
pub mod loaded;
pub mod codecs;
pub mod decoration;
pub mod effect;
pub mod font;
pub mod format;
pub mod graphics;
pub mod grid;
pub mod line;
pub mod lock;
pub mod matrix;
pub mod numbering;
pub mod page;
pub mod paint;
pub mod pen;
pub mod pixel;
pub mod ramp;
pub mod region;
pub mod path;
pub mod path_gradient;
pub mod ranges;
pub mod states;
pub mod status;
pub mod stroke;
pub mod text;
pub mod warp;

use sake_raster::geom;
use sake_vector::real::Real;

/// GDI+ の単精度の点。
pub type Point = geom::Point<Real>;
