//! 文章の割り付けと寸法の計算。

pub mod copied;
pub mod fit;
pub mod kinds;
pub mod layout;
pub mod measure;
pub mod outline;
pub mod pace;
pub mod place;
#[cfg(kani)]
mod proofs;
pub mod scripts;
pub mod spread;

/// 空白。
pub const SPACE: u16 = 0x20;
/// 改行しない空白。
pub const GLUE: u16 = 0xa0;
