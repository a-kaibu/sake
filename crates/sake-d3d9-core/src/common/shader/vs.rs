//! vs_1_0 と vs_1_1 の頂点シェーダー。命令の形は型で分け、引数の数の合わない命令は作れない。
//!
//! 実機 (guest/d3d8vs.golden) が拒むもの: sub、一つの命令で二つの違う入力を読むこと、xyzw を書く frc、oPos を書かないもの、宣言に無い
//! 入力を読むもの。測っていない語は [`Fault::Unmeasured`]。

#[cfg(test)]
mod tests;

use std::num::TryFromIntError;
use sake_num::{Absent, OrAbsent};
use super::{DEF, Fault, Value, instructions, lane};

mod types;
mod run;
mod decode;

pub use types::{Binary, Dest, Instruction, Lane, Mask, Matrix, Output, Outputs, Program, Register, Source, Target, Unary};
use decode::*;

/// 定数のレジスターの数。
pub const CONSTANTS: usize = 96;
/// 一時レジスターの数。
pub const TEMPS: usize = 12;
/// 入力のレジスターの数。
pub const INPUTS: usize = 16;
/// 色の出力の数。
pub const COLORS: usize = 2;
/// テクスチャ座標の出力の数。
pub const COORDINATES: usize = 8;

/// 版の語。
const VERSIONS: [u32; 2] = [0xFFFE_0100, 0xFFFE_0101];
/// 引数の語の印。
const OPERAND: u32 = 0x8000_0000;
