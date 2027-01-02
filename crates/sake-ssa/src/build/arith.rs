//! 加減乗除と論理の演算と、そのフラグ。

use sake_isa::Sign;
use sake_cpu::Flags;
use crate::ir::{Bin, Node, Value, Wide};
use crate::isa::{Isa, Word};
use super::{Breadth, Builder, Divided, Doubled, position};

impl<M: Isa> Builder<M> {
    /// 0 か 1 の値をビット `flag` へ置いた値。
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Value)]
    pub(super) fn place(&mut self, one: Value, flag: u32) -> Value {
        self.bin_n(Bin::Shl, one, position(flag))
    }

    /// 0 か 1 の値の組から、フラグのビットの値を作る。
    #[flux_rs::spec(fn(&mut Self, &[(Value, u32)]) -> Value)]
    pub(crate) fn compose(&mut self, bits: &[(Value, u32)]) -> Value {
        let mut out = self.c(M::Word::from(0));
        for (one, flag) in bits {
            let placed = self.place(*one, *flag);
            out = self.bin(Bin::Or, out, placed);
        }
        out
    }

    /// 結果 (幅の中) から決まる SF・ZF・PF。
    #[flux_rs::spec(fn(&mut Self, _, Value) -> [(Value, u32); 3])]
    pub(crate) fn szp(&mut self, width: impl Breadth, result: Value) -> [(Value, u32); 3] {
        let sf = self.msb(width, result);
        let zero = self.c(M::Word::from(0));
        let zf = self.bin(Bin::Eq, result, zero);
        let mut x = self.bin_n(Bin::And, result, 0xFF);
        for by in [4, 2, 1] {
            let shifted = self.bin_n(Bin::Shr, x, by);
            x = self.bin(Bin::Xor, x, shifted);
        }
        let odd = self.bin_n(Bin::And, x, 1);
        let pf = self.not1(odd);
        [(sf, Flags::SF), (zf, Flags::ZF), (pf, Flags::PF)]
    }

    /// `alu::imul_truncating`: 幅 `width` に切った積と STATUS のフラグの値。CF・OF は積が幅に収まらない
    /// ときに立ち、他の状態フラグ (未定義) は参照実行器と同じく 0。
    ///
    /// # 契約
    /// - 後: sake-cpu の alu::imul_truncating と同じ (幅 `width` の切った積, STATUS のフラグの値) @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    pub(crate) fn imul(&mut self, width: impl Breadth, a: Value, b: Value) -> (Value, Value) {
        let (low, _, flags) = self.widening(Sign::Signed, width, a, b);
        (low, flags)
    }

    /// `alu::mul`・`alu::imul` (`sign` が `Signed`) の幅の 2 倍の積: 下位、上位 (どちらも幅に切った値) と STATUS のフラグの値。
    /// CF・OF は積が下位に収まらない (符号なしは上位が 0 でない、符号つきは下位を符号拡張した値と積が違う) ときに
    /// 立ち、他の状態フラグ (未定義) は参照実行器と同じく 0。`a`・`b` は幅 `width` の値 (0 で広げた)。
    ///
    /// # 契約
    /// - 前: `a`・`b` は幅 `width` の値 @caller
    /// - 後: sake-cpu の alu::mul・alu::imul と同じ (積の下位, 積の上位, STATUS のフラグの値)。32 ビットの上位は上位の積 (MulHighU・MulHigh)、狭い幅は 32 ビットの積を幅だけずらす @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    pub(crate) fn widening(&mut self, sign: Sign, width: impl Breadth, a: Value, b: Value) -> (Value, Value, Value) {
        let (a, b) = if sign.is_signed() { (self.sign_extend(width, a), self.sign_extend(width, b)) } else { (a, b) };
        let product = self.bin(Bin::Mul, a, b);
        let (high, over) = if width.fills::<M::Word>() {
            let high = self.bin(if sign.is_signed() { Bin::MulHigh } else { Bin::MulHighU }, a, b);
            // 符号つきは上位が下位の符号の続きなら収まる。
            let fits = if sign.is_signed() {
                let sign = self.bin_n(Bin::Sar, product, M::Word::BITS.wrapping_sub(1));
                self.bin(Bin::Eq, high, sign)
        } else {
                self.bin_n(Bin::Eq, high, 0)
            };
            (high, self.not1(fits))
        } else {
            // 狭い幅の積は一語に収まる。上位は幅だけずらして切り、収まるかは下位を広げ直して積と比べる。
            let shifted = self.bin_n(Bin::Shr, product, width.bits());
            let high = self.bin_c(Bin::And, shifted, width.cover());
            let low = self.bin_c(Bin::And, product, width.cover());
            let back = if sign.is_signed() { self.sign_extend(width, low) } else { low };
            let fits = self.bin(Bin::Eq, back, product);
            (high, self.not1(fits))
        };
        let flags = self.compose(&[(over, Flags::CF), (over, Flags::OF)]);
        let low = self.bin_c(Bin::And, product, width.cover());
        (low, high, flags)
    }

    /// `alu::div`・`alu::idiv` (`sign` が `Signed`): 商と余り (#DE の入力では意味の無い値) と、0 で割るか (0 か 1) と、商が
    /// 幅に収まらないか (0 か 1)。`low`・`high`・`divisor` は幅 `width` の値 (0 で広げた)。32 ビットは 64 ビットを
    /// 32 ビットで割る演算 ([`Wide`]) で、狭い幅は被除数が 32 ビットに収まるので 32 ビットの割り算の後で商が幅に
    /// 収まるかを確かめる。
    ///
    /// # 契約
    /// - 前: `low`・`high`・`divisor` は幅 `width` の値 @caller
    /// - 後: sake-cpu の alu::div・alu::idiv と同じ (#DE にならない入力の商と余りを幅に切った値, 除数が 0 なら 1, 商が幅に収まらなければ 1) @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    pub(crate) fn divide(&mut self, sign: Sign, width: impl Breadth, low: Value, high: Value, divisor: Value) -> Divided {
        let zero = self.bin_n(Bin::Eq, divisor, 0);
        let (div, rem, over) = if sign.is_signed() { (Wide::DivS, Wide::RemS, Wide::OverS) } else { (Wide::DivU, Wide::RemU, Wide::OverU) };
        let (hi, lo, by) = match (width.fills::<M::Word>(), sign) {
            (true, _) => (high, low, divisor),
            (false, Sign::Unsigned) => {
                let up = self.bin_n(Bin::Shl, high, width.bits());
                let joined = self.bin(Bin::Or, up, low);
                (self.c(M::Word::from(0)), joined, divisor)
            }
            (false, Sign::Signed) => {
                let up = self.bin_n(Bin::Shl, high, width.bits());
                let joined = self.bin(Bin::Or, up, low);
                // 被除数は幅の 2 倍の符号つき整数 (8 ビットなら 16 ビット)。
                let joined = self.sign_extend(Doubled(width), joined);
                let sign = self.bin_n(Bin::Sar, joined, M::Word::BITS.wrapping_sub(1));
                let by = self.sign_extend(width, divisor);
                (sign, joined, by)
            }
        };
        let quotient = self.intern(Node::Wide(div, hi, lo, by));
        let remainder = self.intern(Node::Wide(rem, hi, lo, by));
        let wide_over = self.intern(Node::Wide(over, hi, lo, by));
        let over = match (width.fills::<M::Word>(), sign) {
            (true, _) => wide_over,
            // 符号なしの狭い幅は 32 ビットでは溢れない。商が幅の最大を超えれば収まらない。
            (false, Sign::Unsigned) => {
                let mask = self.c(width.cover());
                self.bin(Bin::Ult, mask, quotient)
            }
            // 符号つきの狭い幅: 32 ビットで溢れる (-2^31 / -1) か、商を幅で切って符号を広げ直すと変わる。
            (false, Sign::Signed) => {
                let back = self.sign_extend(width, quotient);
                let fits = self.bin(Bin::Eq, back, quotient);
                let narrow = self.not1(fits);
                self.bin(Bin::Or, wide_over, narrow)
            }
        };
        let quotient = self.bin_c(Bin::And, quotient, width.cover());
        let remainder = self.bin_c(Bin::And, remainder, width.cover());
        Divided { quotient, remainder, zero, over }
    }

    /// `alu::add`: 結果と STATUS のフラグの値。`carry` は 0 か 1。
    ///
    /// # 契約
    /// - 後: sake-cpu の alu::add と同じ式の (幅 `width` の結果, STATUS のフラグの値)。`carry` は 0 か 1 @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(crate) fn add(&mut self, width: impl Breadth, a: Value, b: Value, carry: Value) -> (Value, Value) {
        let (a, b, r) = self.carried(Bin::Add, width, a, b, carry);
        // 繰り上がりは、結果が a より小さいか、a と等しくて carry が 1 のとき。
        let cf = self.below_or_same(r, a, carry);
        let ab = self.bin(Bin::Xor, a, b);
        let ar = self.bin(Bin::Xor, a, r);
        let br = self.bin(Bin::Xor, b, r);
        let both = self.bin(Bin::And, ar, br);
        self.arith_flags(width, r, cf, ab, both)
    }

    /// `alu::sub`: 結果と STATUS のフラグの値。`borrow` は 0 か 1。
    ///
    /// # 契約
    /// - 後: sake-cpu の alu::sub と同じ式の (幅 `width` の結果, STATUS のフラグの値)。`borrow` は 0 か 1 @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(crate) fn sub(&mut self, width: impl Breadth, a: Value, b: Value, borrow: Value) -> (Value, Value) {
        let (a, b, r) = self.carried(Bin::Sub, width, a, b, borrow);
        // 借りは a < b + borrow、すなわち a < b か、a = b で borrow が 1 のとき。
        let cf = self.below_or_same(a, b, borrow);
        let ab = self.bin(Bin::Xor, a, b);
        let ar = self.bin(Bin::Xor, a, r);
        let both = self.bin(Bin::And, ab, ar);
        self.arith_flags(width, r, cf, ab, both)
    }

    /// `width` に切った `a`・`b` と、`(a op b) op carry` を `width` に切った結果。
    /// 幅が一語なら切る必要はなく、carry が 0 の定数なら二度目の演算は要らない (畳まれる式を作らない)。
    pub(crate) fn carried(&mut self, op: Bin, width: impl Breadth, a: Value, b: Value, carry: Value) -> (Value, Value, Value) {
        let fills = width.fills::<M::Word>();
        let (a, b) = if fills { (a, b) } else { (self.bin_c(Bin::And, a, width.cover()), self.bin_c(Bin::And, b, width.cover())) };
        let once = self.bin(op, a, b);
        let zero = matches!(self.nodes.get(carry.index()), Some(Node::Const(k)) if *k == M::Word::from(0));
        let twice = if zero { once } else { self.bin(op, once, carry) };
        (a, b, if fills { twice } else { self.bin_c(Bin::And, twice, width.cover()) })
    }

    /// `x < y`、または `x = y` で `carry` が 1 (足し算の繰り上がりと引き算の借り)。
    pub(crate) fn below_or_same(&mut self, x: Value, y: Value, carry: Value) -> Value {
        let below = self.bin(Bin::Ult, x, y);
        let same = self.bin(Bin::Eq, x, y);
        let same = self.bin(Bin::And, same, carry);
        self.bin(Bin::Or, below, same)
    }

    /// 足し算・引き算のフラグ: AF は `ab ^ r` の 4 ビット目、OF は `both` の最上位のビット。
    pub(super) fn arith_flags(&mut self, width: impl Breadth, r: Value, cf: Value, ab: Value, both: Value) -> (Value, Value) {
        let abr = self.bin(Bin::Xor, ab, r);
        let af = self.bit(abr, 4);
        let of = self.msb(width, both);
        let [sf, zf, pf] = self.szp(width, r);
        let flags = self.compose(&[(cf, Flags::CF), pf, (af, Flags::AF), zf, sf, (of, Flags::OF)]);
        (r, flags)
    }

    /// `alu::logic`: 結果と STATUS のフラグの値 (CF・OF・AF は 0)。
    ///
    /// # 契約
    /// - 後: sake-cpu の alu::logic と同じ (幅に切った結果, フラグの値。CF・OF・AF は 0) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(crate) fn logic(&mut self, width: impl Breadth, result: Value) -> (Value, Value) {
        let r = self.bin_c(Bin::And, result, width.cover());
        let [sf, zf, pf] = self.szp(width, r);
        let flags = self.compose(&[pf, zf, sf]);
        (r, flags)
    }
}
