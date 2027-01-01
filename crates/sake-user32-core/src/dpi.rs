//! DPI の意識と、DPI ごとの寸法。
//!
//! 意識の文脈 (DPI_AWARENESS_CONTEXT) は Windows 実機 (guest/dpictx.golden・dpiraw.golden・dpiorder.golden・dpiset.golden・
//! dpimore.golden と manifest の guest/dpimani*.golden) で、寸法は guest/dpimetrics.golden で測った。画面は 96 DPI。

pub mod calls;
pub mod context;
pub mod manifest;
pub mod metrics;
mod minimum;
pub mod prepared;
pub mod shared;
pub mod sizes;
#[cfg(test)]
mod tests;
