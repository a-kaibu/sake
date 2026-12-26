//! Direct3D 9 だけの計算と状態。

pub mod bits;
pub mod block;
pub mod draw;
pub mod indices;
#[cfg(kani)]
mod proofs;
pub mod reset;
pub mod state;
pub mod surface;
