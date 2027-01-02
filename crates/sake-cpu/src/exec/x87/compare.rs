//! 比較の命令。

use sake_isa::QuietNan;

use crate::state::Masked;
use core::cmp::Ordering;
use crate::f80::F80;
use crate::fpu::{C0, C2, C3, condition};
use crate::inst::x87::{Operand, PopCount};
use crate::state::{Flags, RegBits};
use crate::exec::{Bus, Ctx, Done, Exit};
use super::values::operand_exceptions;
use super::{Raised};

impl<B: Bus> Ctx<'_, B> {
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: FCOM・FUCOM の形: ST(0) と `src` を比べた C3・C2・C0 を状態語へ入れ、C1 = 0、`pops` 回下ろす @test(x87_instructions_match_the_real_cpu) @test(ordered_compares_signal_on_a_quiet_nan_and_unordered_do_not)
    /// - 失敗: 変えうる raised.c1, raised.flags, self.bus — 読む前の ST の下位桁あふれと Bus の失敗の理由 (状態語を書く前に抜ける)
    pub(super) fn compare_st(&mut self, src: Operand, pops: PopCount, quiet: QuietNan, raised: &mut Raised) -> Result<Done, Exit> {
        let a = raised.st(&self.old.fpu, 0);
        let (b, exceptions) = self.load_operand(src, raised)?;
        if let (Some(a), Some(b)) = (a, b) {
            raised.add(operand_exceptions(exceptions, None, a, b));
        }
        let order = Self::compare(a, b, quiet, raised);
        raised.c1 = Some(false);
        self.fpu().set_status_bits(Masked { mask: C3 | C2 | C0, value: condition(order) });
        for _ in 0..pops {
            self.fpu().pop();
        }
        Ok(Done::NOTHING)
    }

    /// # 契約
    /// - 後: FCOMI・FUCOMI の形: ST(0) と ST(`src`) を比べた結果を ZF・PF・CF へ入れ (他の状態の旗は 0)、`pop` なら下ろす @test(x87_instructions_match_the_real_cpu) @test(ordered_compares_signal_on_a_quiet_nan_and_unordered_do_not)
    pub(super) fn compare_flags(&mut self, src: RegBits, pop: bool, quiet: QuietNan, raised: &mut Raised) -> Done {
        let (a, b) = (raised.st(&self.old.fpu, 0), raised.st(&self.old.fpu, src));
        let order = Self::compare(a, b, quiet, raised);
        let bits = match order {
            Some(Ordering::Greater) => 0,
            Some(Ordering::Less) => Flags::CF,
            Some(Ordering::Equal) => Flags::ZF,
            None => Flags::ZF | Flags::PF | Flags::CF,
        };
        self.next.flags = self.next.flags.with(Masked { mask: Flags::STATUS, value: bits });
        if pop {
            self.fpu().pop();
        }
        Done::NOTHING
    }

    /// 比べる。どちらかが空きなら、順序が無い (下位桁あふれは `raised` に足してある)。
    ///
    /// # 契約
    /// - 拒む: どちらかが空きなら `None` (順序が無い。下位桁あふれは足してある)
    /// - 後: `a` と `b` の順序。比べて起きた例外を足す (静かな NaN は `quiet` の扱い) @test(x87_instructions_match_the_real_cpu)
    pub(super) fn compare(a: Option<F80>, b: Option<F80>, quiet: QuietNan, raised: &mut Raised) -> Option<Ordering> {
        let (a, b) = (a?, b?);
        let (order, exceptions) = a.compare(b, quiet);
        raised.add(exceptions);
        order
    }
}
