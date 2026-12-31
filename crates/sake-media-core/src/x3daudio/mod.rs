//! X3DAudio (x3daudio1_7.dll と XAudio2 の DLL の中の同じ計算) の、ゲストに依らない部分。

pub mod build;
pub mod calls;
pub mod layout;
pub mod math;
pub mod scene;
pub mod shape;
mod calculate;
mod cones;
mod curves;
mod matrix;
#[cfg(test)]
mod tests;
mod work;

pub use calculate::{Arguments, Setup};
pub use work::{Memory, Stop, calculate};
