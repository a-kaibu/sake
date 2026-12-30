//! Direct3D 9 だけの計算と状態。

pub mod bits;
pub mod block;
pub mod copy;
pub mod draw;
pub mod form;
pub mod indices;
pub mod layout;
pub mod present;
#[cfg(kani)]
mod proofs;
pub mod query;
pub mod reset;
pub mod scale;
pub mod sizes;
pub mod state;
pub mod surface;
pub mod tally;
pub mod window;
