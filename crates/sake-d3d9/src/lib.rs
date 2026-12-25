//! 葉の DLL の d3d8 と d3d9 (Direct3D 8 と 9)。

#[cfg(flux)]
extern crate flux_core;

mod counts;
pub mod d3d8;
pub mod d3d9;
mod sized;
#[cfg(test)]
mod vtables;
