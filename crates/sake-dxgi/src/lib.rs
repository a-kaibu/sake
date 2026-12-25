//! 葉の DLL の dxgi・d3d11・d2d1 (DXGI、Direct3D 11、Direct2D)。

#[cfg(flux)]
extern crate flux_core;

pub mod dxgi;
pub mod d3d10;
pub mod d3d10_1;
pub mod d3d11;
pub mod d2d1;
#[cfg(test)]
mod vtables;
