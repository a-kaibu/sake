//! どの命令を持ち上げるか。持ち上げない命令の前でブロックは終わり、その命令は呼び出し側の
//! 実行器 (参照実行器か baseline の Wasm) が実行する。持ち上げない命令は種類 ([`Unlifted`]) を持ち、
//! 試験 (tests/ssa/support.rs) が全ての種類について、ブロックがその前で正しく終わることを確かめる。

use sake_cpu::Width;
use sake_cpu::alu::Shift;
use sake_cpu::inst::{Op, Rep, SelectorMove, StackOp};

/// 命令の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    /// 分岐でない命令として持ち上げる。
    Body,
    /// 分岐として持ち上げる (ブロックはこの命令で終わる)。
    Branch,
    /// 持ち上げない (ブロックはこの命令の前で終わる)。
    Stops(Unlifted),
}

listed! {
/// 持ち上げない命令の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unlifted {
    /// ROL・ROR・RCL・RCR。
    Rotate,
    /// SHLD・SHRD。
    DoubleShift,
    /// BT・BTS・BTR・BTC。
    Bit,
    /// PUSHAD・POPAD。
    PushPopAll,
    /// PUSHFD・POPFD。
    PushPopFlags,
    /// REP・REPNE つきの文字列命令 (MOVS・CMPS・STOS・LODS・SCAS)。
    Str,
    /// 必ず例外・割り込みになる命令 (INT3・INT n・UD2・HLT・特権命令) と、OF が立っていれば
    /// 例外になる INTO。
    Trap,
    /// 持ち上げない x87 の命令 (80 ビットの値と BCD の読み書き、FLDPI などの丸める定数、三角関数・対数・FPREM・FSCALE・
    /// FXTRACT・FXAM、環境の読み書きと FNSAVE・FRSTOR、FNINIT・FNCLEX、FFREE・FINCSTP・FDECSTP。持ち上げる形は
    /// `lift::x87_lifted`)。
    X87,
    /// 持ち上げない SSE・SSE2 の命令 (パックの浮動小数点の演算・比較・変換、整数の欄の演算、並べ替え、MXCSR の
    /// 読み書き、FXSAVE・FXRSTOR など。持ち上げる形は `lift::sse_lifted`)。
    Sse,
    /// 持ち上げない MMX の命令 (MASKMOVQ と、XMM を読み書きする MOVQ2DQ・MOVDQ2Q・CVTPI2PS など。持ち上げる形は
    /// `lift::mmx_lifted`)。
    Mmx,
    /// CPUID (CPU の機能の表は参照実行器が持つ)。
    Cpuid,
    /// RDTSC (時計は実行の統括が持つ)。
    Rdtsc,
    /// セグメントレジスタの MOV (セレクタは参照実行器の状態、記述子の表は実行の統括が持つ)。
    Segment,
}
}

/// 命令 `op` の扱い。
///
/// # 契約
/// - 後: 命令 `op` の扱い: 持ち上げる分岐でない命令 (割り算を含む) は Body、分岐・呼び出し・復帰は Branch、それ以外はブロックを止める理由 (CF を通る回転・累算器への掛け算・ビットの命令・文字列・割り込み・x87・持ち上げない SSE など) @test(support_matches_what_the_lifter_does) @test(every_unlifted_kind_ends_the_block_before_it)
#[must_use]
pub const fn support(op: Op) -> Support {
    match op {
        Op::Shift { op, .. } => match op {
            Shift::Shl | Shift::Shr | Shift::Sar | Shift::Rol | Shift::Ror => Support::Body,
            Shift::Rcl | Shift::Rcr => Support::Stops(Unlifted::Rotate),
        },
        Op::Call { .. } | Op::Jmp { .. } | Op::Jcc { .. } | Op::Loop { .. } | Op::Ret { .. } => Support::Branch,
        Op::Alu { .. }
        | Op::Test { .. }
        | Op::Mov { .. }
        | Op::MovExtend { .. }
        | Op::Lea { .. }
        | Op::Xchg { .. }
        | Op::Unary { .. }
        | Op::Setcc { .. }
        | Op::Cmov { .. }
        | Op::Stack(StackOp::Push { .. } | StackOp::Pop { .. })
        | Op::Leave
        | Op::Lahf
        | Op::Sahf
        | Op::Flag(_)
        | Op::Extend { .. }
        | Op::SignSplit { .. }
        | Op::Xlat { .. }
        | Op::Bswap { .. }
        | Op::Imul { .. }
        | Op::BitScan { .. }
        | Op::Xadd { .. }
        | Op::Cmpxchg { .. }
        | Op::Cmpxchg8b { .. }
        | Op::DoubleShift { width: Width::W32, .. }
        | Op::Nop | Op::MulDiv { .. } | Op::Str { rep: Rep::None, .. } => Support::Body,
        Op::DoubleShift { width: Width::W8 | Width::W16, .. } => Support::Stops(Unlifted::DoubleShift),
        Op::Bit { .. } => Support::Stops(Unlifted::Bit),
        Op::Stack(StackOp::Pushad { .. } | StackOp::Popad { .. }) => Support::Stops(Unlifted::PushPopAll),
        Op::Stack(StackOp::Pushf { .. } | StackOp::Popf { .. }) => Support::Stops(Unlifted::PushPopFlags),
        Op::Str { rep: Rep::Rep | Rep::Repne, .. } => Support::Stops(Unlifted::Str),
        Op::Trap(_) | Op::Into => Support::Stops(Unlifted::Trap),
        Op::X87(op) => {
            if crate::lift::x87_lifted(op) {
                Support::Body
            } else {
                Support::Stops(Unlifted::X87)
            }
        }
        Op::Sse(op) => {
            if crate::lift::sse_lifted(op) {
                Support::Body
            } else {
                Support::Stops(Unlifted::Sse)
            }
        }
        Op::Mmx(op) => {
            if crate::lift::mmx_lifted(op) {
                Support::Body
            } else {
                Support::Stops(Unlifted::Mmx)
            }
        }
        Op::Cpuid => Support::Stops(Unlifted::Cpuid),
        Op::Rdtsc => Support::Stops(Unlifted::Rdtsc),
        Op::Selector(SelectorMove::Store { .. } | SelectorMove::Load { .. }) => Support::Stops(Unlifted::Segment),
    }
}
