//! 画素と 3D の描画の純粋な計算。ゲストの状態もホストも持たない。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod color;
pub mod dither;
pub use sake_geom::division;
pub mod drawing;
pub mod fixed3d;
pub mod gdi;
pub mod grid;
pub mod pixels;
pub mod shading;
pub mod shown;
pub mod single;
pub mod soft3d;
pub mod surface;
pub mod texel;

pub use sake_geom as geom;
