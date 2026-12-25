//! Direct3D 8 だけの計算と状態。

pub mod block;
pub mod depth;
pub mod draw;
pub mod pipeline;
pub mod present;
#[cfg(kani)]
mod proofs;
pub mod state;
