//! 単項の演算と超越関数の命令。

use crate::state::Masked;
use crate::f80::{F80, Function, Precision, Rounding, Trig};
use crate::fpu::C2;
use crate::inst::x87::Unary;
use crate::exec::{Bus, Ctx, Done};
use super::{Raised};

impl<B: Bus> Ctx<'_, B> {
    /// # 契約
    /// - 後: ST(0) に一つの相手の演算 (符号の反転・絶対値・平方根・整数への丸め) を施す。空きなら不定値 @test(x87_instructions_match_the_real_cpu)
    pub(super) fn unary(&mut self, unary: Unary, precision: Precision, rounding: Rounding, raised: &mut Raised) -> Done {
        let value = match raised.st(&self.old.fpu, 0) {
            None => F80::INDEFINITE,
            Some(value) => match unary {
                Unary::Negate => {
                    raised.c1 = Some(false);
                    value.neg()
                }
                Unary::Abs => {
                    raised.c1 = Some(false);
                    value.abs()
                }
                Unary::Sqrt => raised.rounded(value.sqrt(precision, rounding)),
                Unary::Round => raised.rounded(value.round_int(rounding)),
            },
        };
        self.fpu().set_st(0, value);
        Done::NOTHING
    }

    /// 三角関数。ST(0) が空きなら下位桁あふれで不定値 (FSINCOS・FPTAN はさらに不定値を積む)。
    ///
    /// # 契約
    /// - 後: |ST(0)| ≥ 2^63 なら C2 = 1 で何も変えない。他は C2 = 0 で、FSIN・FCOS は ST(0) を結果にし、FSINCOS は ST(0) を sin にして cos を、FPTAN は ST(0) を tan にして 1 を積む。FSINCOS・FPTAN で積む先が空きでなければ、計算せずに上位桁あふれで ST(0) と積む値を不定値にする (C2 = 0)。ST(0) が空きなら下位桁あふれで不定値 (C2 = 0) @test(x87_instructions_match_the_real_cpu)
    pub(super) fn trig(&mut self, function: Function, rounding: Rounding, raised: &mut Raised) -> Done {
        let pushes = matches!(function, Function::SinCos | Function::Tan);
        let Some(value) = raised.st(&self.old.fpu, 0) else {
            self.fpu().set_status_bits(Masked { mask: C2, value: 0 });
            self.fpu().set_st(0, F80::INDEFINITE);
            if pushes {
                self.push_value(None, raised);
            }
            return Done::NOTHING;
        };
        if pushes && !self.old.fpu.room() {
            // 積む先が空きでなければ計算せず、ST(0) も積む値も不定値 (実機で確かめた)。
            self.fpu().set_status_bits(Masked { mask: C2, value: 0 });
            self.fpu().set_st(0, F80::INDEFINITE);
            self.push_value(Some(F80::INDEFINITE), raised);
            return Done::NOTHING;
        }
        match value.trig(function, rounding) {
            Trig::OutOfRange => {
                raised.c1 = Some(false);
                self.fpu().set_status_bits(Masked { mask: C2, value: C2 });
            }
            Trig::Values(first, second) => {
                self.fpu().set_status_bits(Masked { mask: C2, value: 0 });
                // C1 は FPTAN なら tan の切り上げ、FSINCOS なら積む cos の切り上げ (checks/x86-oracle で測った)。
                let up = if function == Function::Tan { first.up } else { second.up };
                let first = raised.rounded(first);
                if pushes {
                    let second_value = second.value;
                    raised.add(second.raised);
                    self.fpu().set_st(0, first);
                    self.push_value(Some(second_value), raised);
                    // 積めたなら上の `up` が C1 になる (積めなければ上位桁あふれの C1 = 1)。
                    if raised.c1 == Some(false) {
                        raised.c1 = Some(up);
                    }
                } else {
                    self.fpu().set_st(0, first);
                }
            }
        }
        Done::NOTHING
    }
}
