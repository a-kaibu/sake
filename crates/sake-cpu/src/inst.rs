//! 命令の意味定義: 解読した一つの命令を、幅・オペランド・作用が分かる形で表す。
//!
//! 参照実行器 ([`crate::exec`]) とコンパイラは、どちらもこの表現から出発する。


pub mod mmx;
pub mod sse;
pub mod x87;

mod selector;
pub use self::selector::SelectorMove;
mod stack;
pub use self::stack::StackOp;
mod operand;
pub use self::operand::{Seg, AddrSize, ScaleBits, MemRef, Place, Value};
mod operation;
pub use self::operation::{Alu, Unary, MulDiv, Count, BitOp, BitIndex, FlagOp, Target, LoopKind, StrOp, Rep};
mod op;
pub use self::op::{OP_BYTES, Op};
mod access;

/// CPU の例外と、ソフトウェア割り込み。ゲストへどう渡すかは Personality が決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    /// 0 で割った、または商が収まらない (#DE)。EIP は命令の先頭。
    DivideError(crate::alu::DivideError),
    /// 命令として定義されていない (#UD)。EIP は命令の先頭。
    InvalidOpcode,
    /// 利用者のコードには許されない命令 (#GP)。EIP は命令の先頭。
    Privileged,
    /// 15 バイトを超える命令 (#GP)。EIP は命令の先頭。
    TooLong,
    /// `INT3`。EIP は命令の次。
    Breakpoint,
    /// `INTO` で OF = 1 だった。EIP は命令の次。
    Overflow,
    /// `INT n`。EIP は命令の次。
    Interrupt(u8),
    /// TF = 1 で一命令を実行した (#DB)。EIP は次の命令。
    SingleStep,
    /// `INT1` (ICEBP) の #DB。EIP は命令の次。
    Int1,
    /// 隠していない x87 の例外が待つところで、待つ x87 の命令を始めた (#MF)。EIP は命令の先頭で、
    /// 状態は命令の前のまま。
    FloatError(crate::fpu::FloatPending),
    /// SSE の命令が隠していない例外を起こした (#XM)。値は起きた例外のうち隠していないもの (MXCSR の並び)。
    /// EIP は命令の先頭で、XMM と書き込みは命令の前のまま (MXCSR のフラグだけ立つ)。
    SimdError(crate::f80::Exceptions),
    /// 利用者のコードに許された命令が、揃っていない番地 (揃った番地を求める SSE の命令) か MXCSR の予約のビット
    /// (LDMXCSR・FXRSTOR)、空のセグメントを通したメモリの読み書きで #GP を起こした。EIP は命令の先頭で、状態は命令の前のまま。
    Protection,
}

/// 命令の読み書きが、他の CPU から一つの不可分な操作に見えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Atomicity {
    /// 普通の命令 (読み出しと書き込みの間に他の CPU が書いてよい)。
    Plain,
    /// LOCK の付いた命令か、メモリと交換する XCHG (暗に LOCK)。メモリを読んで書き換える一組が
    /// 不可分で、前後の読み書きとの順序も保つ (完全なバリア)。
    Locked,
}

/// 解読した命令と、その長さ。
#[flux_rs::refined_by(len: int)]
#[flux_rs::invariant(1 <= len && len <= 15)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inst {
    /// 命令のバイト数 (1 から 15)。
    #[flux_rs::field(u8[len])]
    pub len: u8,
    /// 命令。
    pub op: Op,
    /// 不可分か (逐次の実行では意味は変わらない。並べて動かすときに要る)。
    pub atomicity: Atomicity,
    /// セグメントを替える接頭辞 (無ければ平ら)。メモリに触れない命令に付いていても残す。
    pub seg: Seg,
}

impl Inst {
    /// 長さ `len` バイトの命令 `op` (解読し直さずに命令を組み立てる側が使う)。
    ///
    /// # 契約
    /// - 拒む: `len` が 1 から [`crate::decode::MAX_LEN`] でなければ `None`
    /// - 後: 長さ `len`、命令 `op`、不可分さ `atomicity`、セグメントを替える接頭辞の無い命令 @test(sake-cpu::decode an_instruction_is_built_only_with_a_decodable_length)
    #[must_use]
    pub const fn new(len: u8, op: Op, atomicity: Atomicity) -> Option<Inst> {
        if len == 0 || len > crate::decode::MAX_LEN {
            return None;
        }
        Some(Inst { len, op, atomicity, seg: Seg::Flat })
    }
}
