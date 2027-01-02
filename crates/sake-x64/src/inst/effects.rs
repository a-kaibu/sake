//! 解読した命令と、命令のメモリへの作用。

use sake_cpu::inst::{Alu, BitOp};
use sake_isa::{Addr64, MemFault};

use super::{Atomicity, Op, Place};

impl Op {
    /// メモリのオペランドを読んで同じ場所へ書き戻す命令か。CPU はこの命令の読み出しの失敗も書き込みの失敗として報せる。
    ///
    /// # 契約
    /// - 後: 演算の宛先 (CMP を除く)・単項・シフト・二重シフト・BTS・BTR・BTC・XCHG・XADD・CMPXCHG・CMPXCHG16B がメモリなら `true` @test(random_instructions_match_the_cpu)
    #[must_use]
    pub const fn writes_back_memory(self) -> bool {
        let place = match self {
            Op::Alu { op: Alu::Add | Alu::Or | Alu::Adc | Alu::Sbb | Alu::And | Alu::Sub | Alu::Xor, dst, .. }
            | Op::Unary { dst, .. }
            | Op::Shift { dst, .. }
            | Op::DoubleShift { dst, .. }
            | Op::Xadd { dst, .. }
            | Op::Cmpxchg { dst, .. } => dst,
            Op::Xchg { a, .. } => a,
            Op::Bit { op: BitOp::Set | BitOp::Reset | BitOp::Complement, base, .. } => base,
            Op::CmpxchgPair { mem, .. } => Place::Mem(mem),
            Op::Alu { op: Alu::Cmp, .. }
            | Op::Bit { op: BitOp::Test, .. }
            | Op::Test { .. }
            | Op::Mov { .. }
            | Op::MovExtend { .. }
            | Op::Lea { .. }
            | Op::MulDiv { .. }
            | Op::Imul { .. }
            | Op::BitScan { .. }
            | Op::Bits(..)
            | Op::Bswap { .. }
            | Op::Setcc { .. }
            | Op::Cmov { .. }
            | Op::Lahf
            | Op::Sahf
            | Op::Flag(_)
            | Op::Extend { .. }
            | Op::SignSplit { .. }
            | Op::Xlat { .. }
            | Op::Str { .. }
            | Op::Branch(_)
            | Op::Stack(_)
            | Op::Selector(_)
            | Op::System(_)
            | Op::Far(_)
            | Op::Nop
            | Op::Sse(_)
            | Op::Avx(_)
            | Op::X87 { .. }
            | Op::Mmx { .. }
            | Op::Trap(_)
            | Op::Syscall
            | Op::Cpuid
            | Op::Rdtsc => return false,
        };
        matches!(place, Place::Mem(_))
    }

    /// LOCK の接頭辞を付けられる命令か (書き戻す命令のうち、シフトの他)。
    ///
    /// # 契約
    /// - 後: 演算・単項・BTS・BTR・BTC・XCHG・XADD・CMPXCHG・CMPXCHG16B でメモリへ書き戻すなら `true` @test(sake-x64::iced any_bytes_agree_with_iced)
    #[must_use]
    pub const fn lockable(self) -> bool {
        self.writes_back_memory() && !matches!(self, Op::Shift { .. } | Op::DoubleShift { .. })
    }

    /// この命令の実行で起きたメモリアクセスの失敗 `fault` を報せる形。書き戻す命令の読み出しの失敗は書き込みの失敗にする。
    ///
    /// # 契約
    /// - 後: 書き戻す命令で読み出しの失敗なら書き込みの失敗、他はそのまま @test(random_instructions_match_the_cpu)
    #[must_use]
    pub fn reported(self, fault: MemFault<Addr64>) -> MemFault<Addr64> {
        if self.writes_back_memory() { fault.of_update() } else { fault }
    }
}

/// 解読した命令。
#[flux_rs::refined_by(len: int)]
#[flux_rs::invariant(1 <= len && len <= 15)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inst {
    /// 長さ (1 から 15 バイト)。
    #[flux_rs::field(u8[len])]
    pub len: u8,
    /// 作用。
    pub op: Op,
    /// 不可分か。
    pub atomicity: Atomicity,
}
