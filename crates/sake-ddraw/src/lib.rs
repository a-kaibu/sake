//! 葉の DLL の ddraw (DirectDraw と Direct3D 7 まで) と、Direct3D 8・9 と共通の決まり。

#[cfg(flux)]
extern crate flux_core;

pub mod ddraw;
pub mod d3d;
#[cfg(test)]
mod vtables;
