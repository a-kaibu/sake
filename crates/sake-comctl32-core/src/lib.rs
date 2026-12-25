//! comctl32 の、ゲストにも実行にも触れない計算。

pub mod layout;
pub mod pixels;
pub mod stream;

#[cfg(flux)]
extern crate flux_core;

#[cfg(kani)]
mod proofs;
