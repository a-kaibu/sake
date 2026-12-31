//! 書体の寸法と文字の区切りとバイト形式の計算。

pub mod control;
pub mod encoding;
pub mod enumerating;
pub mod linked;
pub mod listed;
pub mod metrics;
pub mod sansserif;
pub mod substitute;
pub mod system;
pub mod truetype;
pub mod wire;
#[cfg(test)]
pub(crate) mod tests;
