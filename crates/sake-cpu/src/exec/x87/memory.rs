//! 値をメモリやレジスタから読み、書く命令。

use sake_num::{Absent, OrAbsent as _};
use crate::f80::{Exceptions, F80, Integer, Rounded, Rounding};
use crate::inst::MemRef;
use crate::inst::x87::{MoveIf, Operand, Real};
use crate::state::RegBits;
use crate::exec::{Bus, Ctx, Done, Exit, Store, address_of};
use super::{Raised, STACK, holds};
use super::values::int_bytes;

impl<B: Bus> Ctx<'_, B> {
    /// 相手を読み、80 ビットの値にする。ST(i) が空きなら下位桁あふれ (`raised` に足す) で `None`。メモリの
    /// 値の変換で起きた例外 (SNaN の IE、非正規化数の DE) は返すだけで、足すのは呼び出し側。
    pub(super) fn load_operand(&mut self, src: Operand, raised: &mut Raised) -> Result<(Option<F80>, Exceptions), Exit> {
        let converted = |loaded: Rounded| (Some(loaded.value), loaded.raised);
        Ok(match src {
            Operand::St(i) => (raised.st(&self.old.fpu, i), Exceptions::NONE),
            Operand::Real(mem, Real::F32) => converted(F80::from_f32_bits(u32::from_le_bytes(self.load_array(address_of(self.old, mem))?))),
            Operand::Real(mem, Real::F64) => converted(F80::from_f64_bits(u64::from_le_bytes(self.load_array(address_of(self.old, mem))?))),
            Operand::Real(mem, Real::F80) => (Some(F80::from_bytes(self.load_array(address_of(self.old, mem))?)), Exceptions::NONE),
            Operand::Int(mem, integer) => {
                let addr = address_of(self.old, mem);
                let value = match integer {
                    Integer::I16 => i64::from(i16::from_le_bytes(self.load_array(addr)?)),
                    Integer::I32 => i64::from(i32::from_le_bytes(self.load_array(addr)?)),
                    Integer::I64 => i64::from_le_bytes(self.load_array(addr)?),
                };
                (Some(F80::from_i64(value)), Exceptions::NONE)
            }
            Operand::Bcd(mem) => (Some(F80::from_bcd(self.load_array(address_of(self.old, mem))?)), Exceptions::NONE),
        })
    }

    /// `value` を積む。積む先が空きでなければ上位桁あふれ (C1 = 1) で、不定値を積む。読む相手が空きだった
    /// (`value` が `None`、下位桁あふれ) なら、積む先によらず C1 = 0 で不定値を積む (実機で確かめた)。
    ///
    /// # 契約
    /// - 後: `value` を積む。積む先が空きでなければ上位桁あふれ (C1 = 1) で不定値、`value` が `None` なら C1 を変えずに不定値を積む @test(x87_instructions_match_the_real_cpu)
    pub(super) fn push_value(&mut self, value: Option<F80>, raised: &mut Raised) {
        let fpu = self.fpu();
        match value {
            Some(value) if fpu.room() => {
                fpu.push(value);
                raised.c1 = Some(false);
            }
            Some(_) => {
                fpu.push(F80::INDEFINITE);
                raised.flags |= STACK;
                raised.c1 = Some(true);
            }
            None => fpu.push(F80::INDEFINITE),
        }
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: FLD・FILD: `src` を読んで積む。上位桁あふれなら変換の例外は知らせない @test(x87_instructions_match_the_real_cpu)
    /// - 失敗: 変えうる raised.c1, raised.flags, self.bus — 読む前の ST(i) の下位桁あふれと Bus の失敗の理由 (積む前に抜ける)
    pub(super) fn load_st(&mut self, src: Operand, raised: &mut Raised) -> Result<Done, Exit> {
        let (value, exceptions) = self.load_operand(src, raised)?;
        // 上位桁あふれなら、変換の例外 (DE・SNaN の IE) は知らせない (実機で確かめた)。
        if self.old.fpu.room() {
            raised.add(exceptions);
        }
        self.push_value(value, raised);
        Ok(Done::NOTHING)
    }

    /// # 契約
    /// - 後: FCMOVcc: 条件が成り立てば ST(0) を ST(`src`) にする。どちらかが空きなら ST(0) を不定値にする @test(x87_instructions_match_the_real_cpu)
    pub(super) fn move_if(&mut self, cond: MoveIf, src: RegBits, raised: &mut Raised) -> Done {
        let fpu = &self.old.fpu;
        let (a, b) = (raised.st(fpu, 0), raised.st(fpu, src));
        match (a, b) {
            (Some(_), Some(b)) if holds(cond, self.old.flags) => self.fpu().set_st(0, b),
            (Some(_), Some(_)) => {}
            (None, _) | (_, None) => self.fpu().set_st(0, F80::INDEFINITE),
        }
        Done::NOTHING
    }

    /// ST(0) の値 `value` を `dst` へ書く (レジスタなら `next` を変え、メモリなら書き込みを返す)。
    ///
    /// # 契約
    /// - 拒む: 相手がレジスタなら `None` (写しの ST(i) を書く)
    /// - 後: `value` を `dst` の形へ方向 `rounding` で変換したメモリへの書き込み。変換の例外 (DE を除く) と C1 を足す @test(x87_instructions_match_the_real_cpu)
    pub(super) fn store_value(&mut self, dst: Operand, value: F80, rounding: Rounding, raised: &mut Raised) -> Option<Store> {
        let at = |mem: MemRef| address_of(self.old, mem);
        match dst {
            Operand::St(i) => {
                raised.c1.get_or_insert(false);
                self.fpu().set_st(i, value);
                None
            }
            Operand::Real(mem, Real::F32) => {
                let (bits, exceptions, up) = value.store_f32(raised.control);
                raised.stored(exceptions, up);
                Some(Store::bytes(at(mem), &bits.to_le_bytes()))
            }
            Operand::Real(mem, Real::F64) => {
                let (bits, exceptions, up) = value.store_f64(raised.control);
                raised.stored(exceptions, up);
                Some(Store::bytes(at(mem), &bits.to_le_bytes()))
            }
            Operand::Real(mem, Real::F80) => {
                raised.c1.get_or_insert(false);
                Some(Store::bytes(at(mem), &value.to_bytes()))
            }
            Operand::Bcd(mem) => {
                let (bytes, exceptions, up) = value.to_bcd(rounding);
                raised.stored(exceptions, up);
                Some(Store::bytes(at(mem), &bytes))
            }
            Operand::Int(mem, integer) => {
                let (int, exceptions, up) = value.to_int(integer, rounding);
                raised.stored(exceptions, up);
                let bytes = int.to_le_bytes();
                Some(Store::bytes(at(mem), bytes.get(..int_bytes(integer)).absent(Absent::PastEnd, &bytes)))
            }
        }
    }
}
