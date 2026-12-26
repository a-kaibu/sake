//! 指数と剰余の命令 (FSCALE・FXTRACT・FPREM・FPREM1) の作用。

use crate::state::Masked;
use crate::f80::{Exceptions, F80, Math, Rounding};
use crate::fpu::{C0, C2, C3};

use super::super::{Bus, Ctx, Done};
use super::Raised;

impl<B: Bus> Ctx<'_, B> {
    /// # 契約
    /// - 後: FSCALE: ST(0) を `F80::scale` の結果にする。ST(0) か ST(1) が空きなら下位桁あふれで不定値 @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.fpu
    pub(super) fn scale(&mut self, rounding: Rounding, raised: &mut Raised) -> Done {
        let (a, b) = (raised.st(&self.old.fpu, 0), raised.st(&self.old.fpu, 1));
        let value = match (a, b) {
            (Some(a), Some(b)) => raised.rounded(a.scale(b, rounding)),
            (None, _) | (_, None) => F80::INDEFINITE,
        };
        self.fpu().set_st(0, value);
        Done::NOTHING
    }

    /// # 契約
    /// - 後: FXTRACT: ST(0) を指数にして仮数を積む。ST(0) が空きなら下位桁あふれで二つとも不定値、積む先が空きでなければ上位桁あふれで二つとも不定値 @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.fpu
    pub(super) fn extract(&mut self, raised: &mut Raised) -> Done {
        let Some(value) = raised.st(&self.old.fpu, 0) else {
            self.fpu().set_st(0, F80::INDEFINITE);
            self.push_value(None, raised);
            return Done::NOTHING;
        };
        if !self.old.fpu.room() {
            self.fpu().set_st(0, F80::INDEFINITE);
            self.push_value(Some(F80::INDEFINITE), raised);
            return Done::NOTHING;
        }
        let parts = value.extract();
        raised.add(parts.exponent.raised);
        raised.add(parts.significand.raised);
        self.fpu().set_st(0, parts.exponent.value);
        self.push_value(Some(parts.significand.value), raised);
        Done::NOTHING
    }

    /// # 契約
    /// - 後: FPREM・FPREM1: ST(0) を `F80::remainder` の余りにし、C2 を簡約が終わっていないかに、商があればその下位 3 ビットを C0・C3・C1 にする。ST(0) か ST(1) が空きなら下位桁あふれで不定値 (C2 = 0) @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.fpu
    pub(super) fn remainder(&mut self, nearest: bool, raised: &mut Raised) -> Done {
        let (a, b) = (raised.st(&self.old.fpu, 0), raised.st(&self.old.fpu, 1));
        let (Some(a), Some(b)) = (a, b) else {
            self.fpu().set_status_bits(Masked { mask: C2, value: 0 });
            self.fpu().set_st(0, F80::INDEFINITE);
            return Done::NOTHING;
        };
        let remainder = a.remainder(b, nearest);
        // C1 は下で商のビットにする。
        let value = raised.rounded(remainder.value);
        let fpu = self.fpu();
        fpu.set_st(0, value);
        fpu.set_status_bits(Masked { mask: C2, value: if remainder.partial { C2 } else { 0 } });
        if let Some(quotient) = remainder.quotient {
            let bit = |at: u8, flag: u16| if quotient >> at & 1 != 0 { flag } else { 0 };
            fpu.set_status_bits(Masked { mask: C0 | C3, value: bit(2, C0) | bit(1, C3) });
            raised.c1 = Some(quotient & 1 != 0);
        } else {
            raised.c1 = Some(false);
        }
        Done::NOTHING
    }

    /// # 契約
    /// - 後: F2XM1 は ST(0) を `F80::exp2_minus_1` の結果に、FYL2X・FYL2XP1・FPATAN は ST(1) を `F80::log2_times`・`F80::atan2` の結果にして下ろす。読む値が空きなら下位桁あふれで不定値 @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.fpu
    pub(super) fn math(&mut self, math: Math, rounding: Rounding, raised: &mut Raised) -> Done {
        let x = raised.st(&self.old.fpu, 0);
        if math == Math::Exp2Minus1 {
            let value = match x.map(|x| x.exp2_minus_1(rounding)) {
                None => F80::INDEFINITE,
                Some(Some(result)) => raised.rounded(result),
                // 範囲の外 (|x| > 1) は値を変えず、不正確だけを立てる (実機で確かめた)。
                Some(None) => {
                    raised.add(Exceptions::PRECISION);
                    return Done::NOTHING;
                }
            };
            self.fpu().set_st(0, value);
            return Done::NOTHING;
        }
        let y = raised.st(&self.old.fpu, 1);
        let value = match (x, y) {
            (Some(x), Some(y)) => raised.rounded(match math {
                Math::Log2 => x.log2_times(y, false, rounding),
                Math::Log2Plus1 => x.log2_times(y, true, rounding),
                Math::Atan | Math::Exp2Minus1 => x.atan2(y, rounding),
            }),
            (None, _) | (_, None) => F80::INDEFINITE,
        };
        self.fpu().set_st(1, value);
        self.fpu().pop();
        Done::NOTHING
    }
}
