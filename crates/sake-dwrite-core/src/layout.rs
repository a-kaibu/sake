//! 文字のレイアウト (IDWriteTextLayout) の状態と、状態とゲストのメモリだけで答える方法。

pub mod calls;
pub mod grips;
pub mod measured;
#[cfg(kani)]
mod proofs;
pub mod range;
pub mod setters;
pub mod state;
#[cfg(test)]
pub(crate) mod tests;
