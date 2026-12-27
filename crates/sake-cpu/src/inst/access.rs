//! 命令が読み書きするものと、その不可分さ。

use crate::inst::{SelectorMove, StackOp};
use sake_isa::MemFault;
use super::{Alu, BitOp, Op, Place};

impl Op {
    /// この命令の実行で起きたメモリアクセスの失敗 `fault` を報せる形。読んで書き戻す命令の読み出しの失敗は、実機と
    /// 同じく書き込みの失敗にする (参照実行器と翻訳した実行の両方がこれを通す)。
    ///
    /// # 契約
    /// - 後: 読んで書き戻す命令で読み出しの失敗なら書き込みの失敗、他はそのまま @test(sake::guests addr16::the_default_host_matches_windows)
    #[must_use]
    pub fn reported(self, fault: MemFault) -> MemFault {
        if self.writes_back_memory() { fault.of_update() } else { fault }
    }

    /// メモリのオペランドを読んで同じ場所へ書き戻す命令 (読み・変え・書く) か。実機はこの命令の読み出しの
    /// 失敗も書き込みの失敗として報せる (guest/addr16.golden の bts.far)。
    ///
    /// # 契約
    /// - 後: 演算の宛先 (CMP を除く)・単項・シフト・二重シフト・BTS・BTR・BTC・XCHG・XADD・CMPXCHG がメモリなら、CMPXCHG8B ならいつも `true` @test(sake::guests addr16::the_default_host_matches_windows)
    #[must_use]
    pub const fn writes_back_memory(self) -> bool {
        let place = match self {
            Op::Alu { op, dst, .. } => match op {
                Alu::Cmp => return false,
                Alu::Add | Alu::Or | Alu::Adc | Alu::Sbb | Alu::And | Alu::Sub | Alu::Xor => dst,
            },
            Op::Unary { dst, .. } | Op::Shift { dst, .. } | Op::DoubleShift { dst, .. } | Op::Xadd { dst, .. } | Op::Cmpxchg { dst, .. } => dst,
            Op::Cmpxchg8b { .. } => return true,
            Op::Xchg { a, .. } => a,
            Op::Bit { op, base, .. } => match op {
                BitOp::Test => return false,
                BitOp::Set | BitOp::Reset | BitOp::Complement => base,
            },
            Op::Test { .. }
            | Op::Mov { .. }
            | Op::MovExtend { .. }
            | Op::Lea { .. }
            | Op::MulDiv { .. }
            | Op::Imul { .. }
            | Op::BitScan { .. }
            | Op::Bswap { .. }
            | Op::Setcc { .. }
            | Op::Cmov { .. }
            | Op::Stack(
                StackOp::Push { .. }
                | StackOp::Pop { .. }
                | StackOp::Pushad { .. }
                | StackOp::Popad { .. }
                | StackOp::Pushf { .. }
                | StackOp::Popf { .. },
            )
            | Op::Lahf
            | Op::Sahf
            | Op::Flag(_)
            | Op::Extend { .. }
            | Op::SignSplit { .. }
            | Op::Xlat { .. }
            | Op::Call { .. }
            | Op::Jmp { .. }
            | Op::Jcc { .. }
            | Op::Loop { .. }
            | Op::Ret { .. }
            | Op::Leave
            | Op::Str { .. }
            | Op::Nop
            | Op::Trap(_)
            | Op::Into
            | Op::X87(_)
            | Op::Sse(_)
            | Op::Mmx(_)
            | Op::Cpuid
            | Op::Rdtsc
            | Op::Selector(SelectorMove::Store { .. } | SelectorMove::Load { .. }) => return false,
        };
        matches!(place, Place::Mem(_))
    }
}
