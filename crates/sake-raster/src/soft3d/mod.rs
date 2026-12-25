//! Direct3D 7 のソフトウェアラスタライザ (RGB Emulation・MMX)。
//!
//! 辺の歩みと色の帯は d3dim700.dll の計算の順のまま行うので、被覆も色も 1 ビットまで実機と同じになる。
//! 規則とその測定は kikizake の spec/d3d7.txt (D3D7.TRI.*・D3D7.GOURAUD) にある。

pub mod clip;
pub mod float;
pub mod level;
pub mod light;
pub mod line;
pub mod near;
pub mod output;
pub mod paint;
pub mod stage;
pub mod texture;
#[cfg(kani)]
mod proofs;
pub mod planes;
pub mod range;
pub mod triangle;
pub mod vertex;

/// 数えられない大きさの図形。座標か傾きが実機の 32 ビットの整数に入らず、Windows の答えを測っていない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beyond;
