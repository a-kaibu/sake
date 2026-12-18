//! ole32 の関数と、その状態。

pub(super) mod coinit;
pub mod com;
pub(super) mod stream;

#[cfg(kani)]
mod proofs;
