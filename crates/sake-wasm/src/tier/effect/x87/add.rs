//! 80 ビットの形の x87 の足し算と引き算 ([`super::inline`])。
//!
//! 絶対値の大きい方を x、小さい方を y にして、y を指数の差だけ右へ寄せる (落ちたビットは下位の 64 ビットに残し、
//! それより下は最下位のビットにまとめる)。和か差を正規化すれば、丸めは掛け算と同じ。

use sake_ssa::ir::Step;
use wasm_encoder::{BlockType, Instruction};

use crate::float::Op;
use crate::tier::Tier;

impl Tier<'_> {
    /// `a + b` (`op` が引き算なら `a - b`) の新しい値の組。
    ///
    /// # 契約
    /// - 後: 参照実行器の FADD・FSUB と同じ値と状態の答えを置く命令を足す。速い道の条件を外れれば `env.float` を呼ぶ @test(extended_sums_match_the_reference)
    #[flux_rs::spec(fn(&mut Self, Op, [u32; 2], Option<Step>, u32) -> u32)]
    pub(super) fn x87_summed(&mut self, op: Op, [a, b]: [u32; 2], before: Option<Step>, step: u32) -> u32 {
        let flip = if op == Op::Sub { 0x8000 } else { 0 };
        self.x87_inline(op, [a, b], before, step, |tier| {
            tier.x87_aligned([a, b], flip);
            tier.x87_added([a, b], flip);
        })
    }

    /// 大きい方の仮数を `product[2]`、小さい方を右へ寄せた上位と下位を `product[3]`・`product[4]`、指数を `tmp[1]`、
    /// 大きい方の符号を `sign` に置く。
    fn x87_aligned(&mut self, [a, b]: [u32; 2], flip: u32) {
        let l = self.x87.locals;
        let [_, _, _, high, low] = l.product;
        let distance = l.distance;
        // a の方が大きいか等しい: 指数が大きいか、指数が同じで仮数が小さくない。
        self.x87_exponent_field(a);
        self.x87_exponent_field(b);
        self.op(Instruction::I32GtU);
        self.x87_exponent_field(a);
        self.x87_exponent_field(b);
        self.op(Instruction::I32Eq);
        self.op(Instruction::LocalGet(a));
        self.op(Instruction::LocalGet(b));
        self.op(Instruction::I64GeU);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Or);
        self.op(Instruction::If(BlockType::Empty));
        self.x87_ordered(a, b, 0);
        self.op(Instruction::Else);
        self.x87_ordered(b, a, flip);
        self.op(Instruction::End);
        // y を寄せる。差が 0 ならそのまま、64 未満なら二つの欄に分ける。
        self.op(Instruction::LocalGet(distance));
        self.op(Instruction::I32Eqz);
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::I64Const(0));
        self.op(Instruction::LocalSet(low));
        self.op(Instruction::Else);
        self.op(Instruction::LocalGet(distance));
        self.konst(64);
        self.op(Instruction::I32LtU);
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::LocalGet(high));
        self.konst(64);
        self.op(Instruction::LocalGet(distance));
        self.op(Instruction::I32Sub);
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64Shl);
        self.op(Instruction::LocalSet(low));
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::LocalGet(distance));
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64ShrU);
        self.op(Instruction::LocalSet(high));
        self.op(Instruction::Else);
        self.x87_far(high, low);
        self.op(Instruction::End);
        self.op(Instruction::End);
    }

    /// `x` を大きい方、`y` を小さい方として置く (`y` の仮数は `product[3]` に寄せる前のまま置く)。`flip` は引き算で
    /// `x` が引く数のときに返す符号。
    fn x87_ordered(&mut self, x: u32, y: u32, flip: u32) {
        let l = self.x87.locals;
        let [_, _, larger, high, _] = l.product;
        self.op(Instruction::LocalGet(x));
        self.op(Instruction::LocalSet(larger));
        self.op(Instruction::LocalGet(y));
        self.op(Instruction::LocalSet(high));
        self.x87_exponent_field(x);
        self.op(Instruction::LocalTee(l.tmp[1]));
        self.x87_exponent_field(y);
        self.op(Instruction::I32Sub);
        self.op(Instruction::LocalSet(l.distance));
        self.op(Instruction::LocalGet(l.exponent(x)));
        self.konst(flip);
        self.op(Instruction::I32Xor);
        self.konst(0x8000);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalSet(l.sign));
    }

    /// 指数の欄 (符号を除いた 15 ビット) を積む。
    fn x87_exponent_field(&mut self, value: u32) {
        self.op(Instruction::LocalGet(self.x87.locals.exponent(value)));
        self.konst(0x7FFF);
        self.op(Instruction::I32And);
    }

    /// 指数の差が 64 以上: 上位は 0、下位は寄せた仮数で、落ちたビットがあれば最下位を立てる。128 以上なら 1。
    fn x87_far(&mut self, high: u32, low: u32) {
        let distance = self.x87.locals.distance;
        self.op(Instruction::LocalGet(distance));
        self.konst(128);
        self.op(Instruction::I32LtU);
        self.op(Instruction::If(BlockType::Empty));
        // 落ちるのは仮数の下の (差 - 64) ビット (64 を引いた数は 64 を法にするシフトの数と同じ)。
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::LocalGet(distance));
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64ShrU);
        self.op(Instruction::LocalTee(low));
        self.op(Instruction::LocalGet(distance));
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64Shl);
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::I64Ne);
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::I64Or);
        self.op(Instruction::LocalSet(low));
        self.op(Instruction::Else);
        self.op(Instruction::I64Const(1));
        self.op(Instruction::LocalSet(low));
        self.op(Instruction::End);
        self.op(Instruction::I64Const(0));
        self.op(Instruction::LocalSet(high));
    }

    /// 符号が同じなら足し、違えば引いて、正規化した仮数を `product[0]`・`product[1]` に置く。差が 0 か、上位の 64 ビットが
    /// 0 になるときは、指数を範囲の外にして `env.float` に任せる。
    fn x87_added(&mut self, [a, b]: [u32; 2], flip: u32) {
        let l = self.x87.locals;
        let [high, low, larger, small_high, small_low] = l.product;
        let exponent = l.tmp[1];
        self.op(Instruction::LocalGet(l.exponent(a)));
        self.op(Instruction::LocalGet(l.exponent(b)));
        self.op(Instruction::I32Xor);
        self.konst(flip);
        self.op(Instruction::I32Xor);
        self.konst(0x8000);
        self.op(Instruction::I32And);
        self.op(Instruction::If(BlockType::Empty));
        // 引く: (larger, 0) - (small_high, small_low)。
        self.op(Instruction::I64Const(0));
        self.op(Instruction::LocalGet(small_low));
        self.op(Instruction::I64Sub);
        self.op(Instruction::LocalSet(low));
        self.op(Instruction::LocalGet(larger));
        self.op(Instruction::LocalGet(small_high));
        self.op(Instruction::I64Sub);
        self.op(Instruction::LocalGet(small_low));
        self.op(Instruction::I64Const(0));
        self.op(Instruction::I64Ne);
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64Sub);
        self.op(Instruction::LocalTee(high));
        self.op(Instruction::I64Eqz);
        self.op(Instruction::If(BlockType::Empty));
        self.konst(0);
        self.op(Instruction::LocalSet(exponent));
        self.op(Instruction::Else);
        self.x87_shifted_up(high, low);
        self.op(Instruction::End);
        self.op(Instruction::Else);
        // 足す: 上位が 2^64 を越えたら一つ右へ寄せる。
        self.op(Instruction::LocalGet(small_low));
        self.op(Instruction::LocalSet(low));
        self.op(Instruction::LocalGet(larger));
        self.op(Instruction::LocalGet(small_high));
        self.op(Instruction::I64Add);
        self.op(Instruction::LocalTee(high));
        self.op(Instruction::LocalGet(larger));
        self.op(Instruction::I64LtU);
        self.op(Instruction::If(BlockType::Empty));
        self.x87_shifted_down(high, low);
        self.op(Instruction::End);
        self.op(Instruction::End);
    }

    /// 最上位が 1 になるまで左へ寄せ、その分だけ指数を引く (`high` は 0 でない)。指数が 0 以下になれば、丸めの側が
    /// 範囲の外として扱う (32 ビットで回り、大きな数になる)。
    fn x87_shifted_up(&mut self, high: u32, low: u32) {
        let l = self.x87.locals;
        let (exponent, shift) = (l.tmp[1], l.distance);
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::I64Clz);
        self.op(Instruction::I32WrapI64);
        self.op(Instruction::LocalSet(shift));
        // 下位から入るビットは low >> (64 - shift)。shift が 0 でも 64 のシフトにならないように二回に分ける。
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::LocalGet(shift));
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64Shl);
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::I64Const(1));
        self.op(Instruction::I64ShrU);
        self.konst(63);
        self.op(Instruction::LocalGet(shift));
        self.op(Instruction::I32Sub);
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64ShrU);
        self.op(Instruction::I64Or);
        self.op(Instruction::LocalSet(high));
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::LocalGet(shift));
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64Shl);
        self.op(Instruction::LocalSet(low));
        self.op(Instruction::LocalGet(exponent));
        self.op(Instruction::LocalGet(shift));
        self.op(Instruction::I32Sub);
        self.op(Instruction::LocalSet(exponent));
    }

    /// 和の桁あふれ: 一つ右へ寄せ (落ちるビットは最下位にまとめる)、最上位を立て、指数を増やす。
    fn x87_shifted_down(&mut self, high: u32, low: u32) {
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::I64Const(1));
        self.op(Instruction::I64ShrU);
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::I64Const(1));
        self.op(Instruction::I64And);
        self.op(Instruction::I64Or);
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::I64Const(63));
        self.op(Instruction::I64Shl);
        self.op(Instruction::I64Or);
        self.op(Instruction::LocalSet(low));
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::I64Const(1));
        self.op(Instruction::I64ShrU);
        self.op(Instruction::I64Const(i64::MIN));
        self.op(Instruction::I64Or);
        self.op(Instruction::LocalSet(high));
        self.x87_exponent_up();
    }
}
