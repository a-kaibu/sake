//! どの命令を持ち上げるか。持ち上げない命令の前でブロックは終わり、その命令は呼び出し側の
//! 実行器 (参照実行器か baseline の Wasm) が実行する。持ち上げない命令の種類 ([`Unlifted`]) は
//! 台帳 docs/ssa-ops.toml に、理由と、そこでブロックが正しく終わることを確かめる試験と一緒に
//! 並べる (lint ssa-ledger が対応を確かめる)。

use sake_cpu::alu::Shift;
use sake_cpu::inst::Op;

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

/// 持ち上げない命令の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unlifted {
    /// ROL・ROR・RCL・RCR。
    Rotate,
    /// MUL・IMUL (一つのオペランド)・DIV・IDIV。
    MulDiv,
    /// IMUL (二つ・三つのオペランド)。
    Imul,
    /// SHLD・SHRD。
    DoubleShift,
    /// BT・BTS・BTR・BTC。
    Bit,
    /// BSF・BSR。
    BitScan,
    /// XADD。
    Xadd,
    /// CMPXCHG。
    Cmpxchg,
    /// PUSHAD・POPAD。
    PushPopAll,
    /// PUSHFD・POPFD。
    PushPopFlags,
    /// 文字列命令 (MOVS・CMPS・STOS・LODS・SCAS、REP つきを含む)。
    Str,
    /// 必ず例外・割り込みになる命令 (INT3・INT n・UD2・HLT・特権命令) と、OF が立っていれば
    /// 例外になる INTO。
    Trap,
    /// x87 の命令 (浮動小数点のスタックと状態語は参照実行器が持つ)。
    X87,
    /// CPUID (CPU の機能の表は参照実行器が持つ)。
    Cpuid,
}

impl Unlifted {
    /// 全ての種類 (台帳の行の順)。
    pub const ALL: [Unlifted; 14] = [
        Unlifted::Rotate,
        Unlifted::MulDiv,
        Unlifted::Imul,
        Unlifted::DoubleShift,
        Unlifted::Bit,
        Unlifted::BitScan,
        Unlifted::Xadd,
        Unlifted::Cmpxchg,
        Unlifted::PushPopAll,
        Unlifted::PushPopFlags,
        Unlifted::Str,
        Unlifted::Trap,
        Unlifted::X87,
        Unlifted::Cpuid,
    ];
}

/// 命令 `op` の扱い。
///
/// # 契約
/// - 前: なし
/// - 後: 命令 `op` の扱い: 持ち上げる分岐でない命令は Body、分岐・呼び出し・復帰は Branch、それ以外はブロックを止める理由 (回転・掛け算と割り算・ビットの命令・文字列・割り込み・x87 など) @test(support_matches_what_the_lifter_does) @test(every_unlifted_kind_ends_the_block_before_it)
#[must_use]
pub const fn support(op: Op) -> Support {
    match op {
        Op::Alu { .. }
        | Op::Test { .. }
        | Op::Mov { .. }
        | Op::MovExtend { .. }
        | Op::Lea { .. }
        | Op::Xchg { .. }
        | Op::Unary { .. }
        | Op::Setcc { .. }
        | Op::Cmov { .. }
        | Op::Push { .. }
        | Op::Pop { .. }
        | Op::Leave
        | Op::Lahf
        | Op::Sahf
        | Op::Flag(_)
        | Op::Extend { .. }
        | Op::SignSplit { .. }
        | Op::Xlat { .. }
        | Op::Bswap { .. }
        | Op::Nop => Support::Body,
        Op::Shift { op, .. } => match op {
            Shift::Shl | Shift::Shr | Shift::Sar => Support::Body,
            Shift::Rol | Shift::Ror | Shift::Rcl | Shift::Rcr => Support::Stops(Unlifted::Rotate),
        },
        Op::Call { .. } | Op::Jmp { .. } | Op::Jcc { .. } | Op::Loop { .. } | Op::Ret { .. } => Support::Branch,
        Op::MulDiv { .. } => Support::Stops(Unlifted::MulDiv),
        Op::Imul { .. } => Support::Stops(Unlifted::Imul),
        Op::DoubleShift { .. } => Support::Stops(Unlifted::DoubleShift),
        Op::Bit { .. } => Support::Stops(Unlifted::Bit),
        Op::BitScan { .. } => Support::Stops(Unlifted::BitScan),
        Op::Xadd { .. } => Support::Stops(Unlifted::Xadd),
        Op::Cmpxchg { .. } => Support::Stops(Unlifted::Cmpxchg),
        Op::Pushad | Op::Popad => Support::Stops(Unlifted::PushPopAll),
        Op::Pushfd | Op::Popfd => Support::Stops(Unlifted::PushPopFlags),
        Op::Str { .. } => Support::Stops(Unlifted::Str),
        Op::Trap(_) | Op::Into => Support::Stops(Unlifted::Trap),
        Op::X87(_) => Support::Stops(Unlifted::X87),
        Op::Cpuid => Support::Stops(Unlifted::Cpuid),
    }
}
