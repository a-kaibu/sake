//! 命令の意味の型。解読器が作り、参照実行器と翻訳器が読む。
//!
//! 別名 (MOV・CMP・LSL の即値など) は元の命令として表す。即値は解読の時に計算し終えた値で持つので、
//! 読む側は欄の組み立てを知らなくてよい。

mod arrange;
mod branch;
mod crypto;
mod data;
mod float;
mod memory;
mod operand;
mod system;
mod vector;
mod vector_memory;

pub use self::arrange::Arrange;
pub use self::branch::{Branch, JumpKind};
pub use self::crypto::{AesOp, Crypto, Sha, ShaPair};
pub use self::data::{CompareWith, Data, Otherwise, Unary};
pub use self::float::{Float, FloatOp, FloatUnary};
pub use self::memory::{Address, AtomicOp, Memory, Order, Pair, Widen, Writeback};
pub use self::operand::{AddSub, Cond, CrcPoly, Extend, FieldFill, Logic, MemSize, MoveWide, Operand, SetFlags, Shift};
pub use self::system::{Barrier, DataCache, Hint, System, SystemRegister, WritableRegister};
pub use self::vector::{Lane, LaneOp, LaneUnary, LongOp, Permute, Saturate, Second, Shape, ShiftOp, Vector, VectorLogic, ZeroTest};
pub use self::vector_memory::{Layout, VectorMemory};

/// 命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inst {
    /// 値を計算する。
    Data(Data),
    /// 飛ぶ。
    Branch(Branch),
    /// 汎用レジスタとメモリの間の命令。
    Memory(Memory),
    /// 要素ごとの整数の命令。
    Vector(Vector),
    /// 要素を動かす命令。
    Arrange(Arrange),
    /// 浮動小数点の命令。
    Float(Float),
    /// 暗号の命令。
    Crypto(Crypto),
    /// SIMD のレジスタとメモリの間の命令。
    VectorMemory(VectorMemory),
    /// システムの命令。
    System(System),
    /// OS を呼ぶ (SVC)。番号の意味は OS が決める。
    SupervisorCall(u16),
    /// デバッガーへ知らせる例外 (BRK)。
    Breakpoint(u16),
}
