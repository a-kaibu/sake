//! Arm64 (sake-arm64、EL0) のブロック: 値は 64 ビットの一語。
//!
//! 完了しない命令の扱いは 64 ビットの x86 ([`crate::x64`]) と同じで、その命令の前の状態で終わり、理由は呼び出し側が参照実行器で
//! 得る。違うのは次の所である。
//!
//! - 条件フラグは、システムレジスタ NZCV の形 (ビット 31 から 28) の一つの値にする。
//! - 排他の印 (LDXR がつけ、STXR が確かめて消す) も入口の状態と命令の後の状態の値にする。印が合うかは普通の式で決まるので、
//!   STXR は条件つきの書き込みになり、成否も値から分かる。
//! - 16 バイトの書き込み (STP など) は一つの作用で、全てを書くか何も書かない。16 バイトの読み出しは 8 バイトの読み出し二つにする
//!   (途中で失敗しても、読んだことは外から見えない)。
//! - FPSR の飽和の印は状態の値で、飽和する命令が足す。ブロックは飽和しても抜けない。




use crate::ir::vector::Packed;
use crate::isa::Isa;

mod arrange;
mod crypto;
mod exec;
mod eval;
mod flags;
mod float;
mod lanes;
pub mod lift;
mod memory;
mod vector;
mod vector_memory;

mod input;
pub use self::input::{Input, INPUTS, VECTORS, with_values};
mod state;
pub use self::state::{State};
mod effect;
pub use self::effect::{Data, Effect};
mod nzcv;
pub use self::nzcv::{LazyNzcv, LazyNzcvKind};
pub(crate) use self::nzcv::{NZCV};

/// Arm64。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arm64;

impl Isa for Arm64 {
    type Word = u64;
    type Input = Input;
    type State = State;
    type Effect = Effect;
    type LazyOp = LazyNzcv;
    type Lanes = Packed;
}

/// Arm64 のブロック。
pub type Block = crate::ir::Block<Arm64>;
