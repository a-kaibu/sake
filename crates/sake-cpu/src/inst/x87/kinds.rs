//! 命令の性質: 番地、待つか、制御の命令か、実モードでの形。

use crate::inst::MemRef;
use super::{StatusTo, X87};

impl X87 {
    /// メモリの相手を番地 `addr` そのもの ([`MemRef::absolute`]) にした命令。Guest SSA は番地を値として持ち、ブロックの
    /// 実行 (sake-ssa の eval) はこの命令を参照実行器で行う。
    ///
    /// # 契約
    /// - 後: メモリの相手の番地だけを `addr` にした同じ命令 (メモリの相手が無ければそのまま) @test(x87_blocks_match_the_reference)
    #[must_use]
    pub const fn at_address(self, addr: u32) -> X87 {
        let mem = MemRef::absolute(addr);
        match self {
            X87::Load(src) => X87::Load(src.at_address(addr)),
            X87::Store { dst, pop, fraction } => X87::Store { dst: dst.at_address(addr), pop, fraction },
            X87::Arith { op, src } => X87::Arith { op, src: src.at_address(addr) },
            X87::Compare { src, pops, unordered } => X87::Compare { src: src.at_address(addr), pops, unordered },
            X87::StoreStatus(StatusTo::Mem(_)) => X87::StoreStatus(StatusTo::Mem(mem)),
            X87::StoreControl(_) => X87::StoreControl(mem),
            X87::LoadControl(_) => X87::LoadControl(mem),
            X87::StoreEnv(_, layout) => X87::StoreEnv(mem, layout),
            X87::LoadEnv(_, layout) => X87::LoadEnv(mem, layout),
            X87::Save(_, layout) => X87::Save(mem, layout),
            X87::Restore(_, layout) => X87::Restore(mem, layout),
            X87::StoreStatus(StatusTo::Ax)
            | X87::Constant(_)
            | X87::StorePopQuiet(_)
            | X87::ArithTo { .. }
            | X87::CompareFlags { .. }
            | X87::Test
            | X87::Examine
            | X87::Unary(_)
            | X87::Trig(_)
            | X87::Math(_)
            | X87::Scale
            | X87::Extract
            | X87::Remainder { .. }
            | X87::Exchange(_)
            | X87::Free { .. }
            | X87::IncrementTop
            | X87::DecrementTop
            | X87::MoveIf { .. }
            | X87::Init
            | X87::ClearExceptions
            | X87::Wait
            | X87::Nop
            | X87::Legacy => self,
        }
    }

    /// 待つ命令か (始める前に、隠していない例外が待っていれば #MF を起こす)。FN* の制御の命令は待たない。
    ///
    /// # 契約
    /// - 後: 始める前に隠していない例外の待ちを見る命令か (FN* の制御の命令と 387 以後の何もしない命令は見ない) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub const fn waits(self) -> bool {
        match self {
            X87::StoreStatus(_) | X87::StoreControl(_) | X87::StoreEnv(..) | X87::Save(..) | X87::Init | X87::ClearExceptions | X87::Legacy => false,
            X87::Load(_)
            | X87::Constant(_)
            | X87::Store { .. }
            | X87::StorePopQuiet(_)
            | X87::Arith { .. }
            | X87::ArithTo { .. }
            | X87::Compare { .. }
            | X87::CompareFlags { .. }
            | X87::Test
            | X87::Examine
            | X87::Unary(_)
            | X87::Trig(_)
            | X87::Math(_)
            | X87::Scale
            | X87::Extract
            | X87::Remainder { .. }
            | X87::Exchange(_)
            | X87::Free { .. }
            | X87::IncrementTop
            | X87::DecrementTop
            | X87::MoveIf { .. }
            | X87::LoadControl(_)
            | X87::LoadEnv(..)
            | X87::Restore(..)
            | X87::Wait
            | X87::Nop => true,
        }
    }

    /// 制御の命令か (最後の命令の場所 = FIP を書き換えない)。
    ///
    /// # 契約
    /// - 後: 制御の命令か (FIP を書き換えない: 状態語・制御語・環境と状態の出し入れ、FNINIT・FNCLEX・FWAIT・何もしない旧い命令) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub const fn control(self) -> bool {
        match self {
            X87::StoreStatus(_)
            | X87::StoreControl(_)
            | X87::LoadControl(_)
            | X87::StoreEnv(..)
            | X87::LoadEnv(..)
            | X87::Save(..)
            | X87::Restore(..)
            | X87::Init
            | X87::ClearExceptions
            | X87::Wait
            | X87::Legacy => true,
            X87::Load(_)
            | X87::Constant(_)
            | X87::Store { .. }
            | X87::StorePopQuiet(_)
            | X87::Arith { .. }
            | X87::ArithTo { .. }
            | X87::Compare { .. }
            | X87::CompareFlags { .. }
            | X87::Test
            | X87::Examine
            | X87::Unary(_)
            | X87::Trig(_)
            | X87::Math(_)
            | X87::Scale
            | X87::Extract
            | X87::Remainder { .. }
            | X87::Exchange(_)
            | X87::Free { .. }
            | X87::IncrementTop
            | X87::DecrementTop
            | X87::MoveIf { .. }
            | X87::Nop => false,
        }
    }

    /// 環境の形を実モードのものにする。
    ///
    /// # 契約
    /// - 後: 環境を出し入れする命令なら形を [`Layout::real`] にしたもの、他は同じ命令 @test(real_mode_environments_hold_linear_addresses)
    #[must_use]
    pub(crate) const fn in_real_mode(self) -> X87 {
        match self {
            X87::StoreEnv(mem, layout) => X87::StoreEnv(mem, layout.real()),
            X87::LoadEnv(mem, layout) => X87::LoadEnv(mem, layout.real()),
            X87::Save(mem, layout) => X87::Save(mem, layout.real()),
            X87::Restore(mem, layout) => X87::Restore(mem, layout.real()),
            X87::Load(_)
            | X87::Store { .. }
            | X87::Arith { .. }
            | X87::Compare { .. }
            | X87::Constant(_)
            | X87::StorePopQuiet(_)
            | X87::ArithTo { .. }
            | X87::CompareFlags { .. }
            | X87::Test
            | X87::Examine
            | X87::Unary(_)
            | X87::Trig(_)
            | X87::Math(_)
            | X87::Scale
            | X87::Extract
            | X87::Remainder { .. }
            | X87::Exchange(_)
            | X87::Free { .. }
            | X87::IncrementTop
            | X87::DecrementTop
            | X87::MoveIf { .. }
            | X87::StoreStatus(_)
            | X87::StoreControl(_)
            | X87::LoadControl(_)
            | X87::Init
            | X87::ClearExceptions
            | X87::Wait
            | X87::Nop
            | X87::Legacy => self,
        }
    }
}
