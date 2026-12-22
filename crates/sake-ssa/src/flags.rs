//! 一つの命令の持ち上げの途中のフラグと、フラグを変える命令の式。32 ビットと 64 ビットの x86 が同じものを使う。

use sake_cpu::Flags;
use sake_cpu::alu::Cond;
use sake_cpu::inst::{Alu, FlagOp, LoopKind, Unary};

use crate::build::{Breadth, Builder};
use crate::ir::{Bin, Lazy, LazyKind, LazyOp, Value};
use crate::isa::Isa;

/// 一つの命令の途中のフラグ。
pub(crate) struct Status<B> {
    /// 命令の前の値。
    old: Value,
    /// 命令の後の値。
    next: Value,
    /// 命令の前の値の遅延した形 (あれば)。
    prior: Option<Lazy<LazyOp<B>>>,
    /// 最後に遅延した形で入れた値と、その形。
    lazy: Option<(Lazy<LazyOp<B>>, Value)>,
}

impl<B: Breadth> Status<B> {
    /// # 契約
    /// - 前: `prior` があれば `flags` と等価な遅延した形 @caller
    /// - 後: 命令の前の値が `flags` で、まだ変えていない状態
    pub(crate) const fn new(flags: Value, prior: Option<Lazy<LazyOp<B>>>) -> Status<B> {
        Status { old: flags, next: flags, prior, lazy: None }
    }

    /// 命令の後の値と、その遅延した形。フラグを変えない命令は前の遅延した形を引き継ぐ。変えた命令は、最後に入れた値が
    /// 遅延した形のときだけその形を持つ (他の式で入れ直したら持たない)。
    ///
    /// # 契約
    /// - 後: 命令の後の値と、それと等価な遅延した形 (あれば) @test(lazy_flags_describe_the_statepoints)
    pub(crate) fn finish(self) -> (Value, Option<Lazy<LazyOp<B>>>) {
        let lazy = if self.next == self.old { self.prior } else { self.lazy.filter(|(_, flags)| *flags == self.next).map(|(lazy, _)| lazy) };
        (self.next, lazy)
    }

    /// # 契約
    /// - 後: 命令の前の値
    pub(crate) const fn old(&self) -> Value {
        self.old
    }

    /// `mask` のフラグを `value` にする。
    ///
    /// # 契約
    /// - 後: 命令の後の値の `mask` のビットを `value` のビットにする
    /// - 変える: self.next, b.full, b.nodes
    ///
    /// 篩型で絞らない: 覆うビットはどの並びでも (立たないビットはそのまま残る)
    #[flux_rs::spec(fn<M>(&mut Self, &mut Builder<M>, u32, Value))]
    pub(crate) fn set<M: Isa>(&mut self, b: &mut Builder<M>, mask: u32, value: Value) {
        let next = self.next;
        self.next = b.with(next, M::Word::from(mask), value);
    }

    /// STATUS のフラグを `value` にし、それが遅延した形 `op` (引数 `x`・`y`) でも表せることを覚える。
    ///
    /// # 契約
    /// - 前: `value` は `op` の x・y の状態フラグの式 (Builder の add・sub・logic) @caller
    /// - 後: 命令の後の値の op.defines() のビットを `value` にし、遅延した形を覚える @test(lazy_flags_describe_the_statepoints)
    /// - 変える: self.next, self.lazy, b.full, b.nodes
    fn set_lazy<M: Isa>(&mut self, b: &mut Builder<M>, op: LazyOp<B>, (x, y): (Value, Value), value: Value) {
        // 演算が決めるビットは apply が作り直すので、前の値はそのビットを落としたものにする (簡約が前の演算のフラグの式から
        // 決めないビットだけを残す: INC・DEC の前の ADD なら CF だけ)。
        let next = self.next;
        let prior = b.bin_c(Bin::And, next, !M::Word::from(op.defines()));
        self.set(b, op.defines(), value);
        self.lazy = Some((Lazy { op, a: x, b: y, prior }, self.next));
    }

    /// シフトと回転のフラグ: 回数 `count` が 0 なら変わらない。
    ///
    /// # 契約
    /// - 後: `count` が 0 でなければ `mask` のビットを `value` のビットにする
    /// - 変える: self.next, b.full, b.nodes
    ///
    /// 篩型で絞らない: 覆うビットはどの並びでも
    #[flux_rs::spec(fn<M>(&mut Self, &mut Builder<M>, u32, Value, Value))]
    pub(crate) fn set_if_counted<M: Isa>(&mut self, b: &mut Builder<M>, mask: u32, value: Value, count: Value) {
        let before = self.next;
        self.set(b, mask, value);
        let changed = self.next;
        let none = b.bin_n(Bin::Eq, count, 0);
        self.next = b.select(none, before, changed);
    }

    /// # 契約
    /// - 後: 条件 `cond` が命令の前のフラグで成り立つか (0 か 1)
    /// - 変える: b.full, b.nodes
    pub(crate) fn cond<M: Isa>(&self, b: &mut Builder<M>, cond: Cond) -> Value {
        if let Some(lazy) = self.prior
            && let Some(predicate) = b.sub_predicate(cond, lazy)
        {
            return predicate;
        }
        b.cond(cond, self.old)
    }

    /// 二項演算 `op` の結果 (CMP なら捨てる差) を作り、フラグを入れる。
    ///
    /// # 契約
    /// - 前: `x`・`y` は幅に収まる @caller
    /// - 後: 参照実行器と同じ結果とフラグ @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.next, self.lazy, b.full, b.nodes
    pub(crate) fn alu<M: Isa>(&mut self, b: &mut Builder<M>, op: Alu, width: B, x: Value, y: Value) -> Value {
        match op {
            Alu::Add => self.add(b, width, x, y),
            Alu::Sub | Alu::Cmp => self.compare(b, width, x, y),
            Alu::Adc | Alu::Sbb => {
                let carry = b.flag(self.old, Flags::CF);
                let (result, flags) = if op == Alu::Adc { b.add(width, x, y, carry) } else { b.sub(width, x, y, carry) };
                self.set(b, Flags::STATUS, flags);
                result
            }
            Alu::And => self.logic(b, Bin::And, width, x, y),
            Alu::Or => self.logic(b, Bin::Or, width, x, y),
            Alu::Xor => self.logic(b, Bin::Xor, width, x, y),
        }
    }

    /// # 契約
    /// - 前: `x`・`y` は幅に収まる @caller
    /// - 後: `x + y` (幅に切る)。フラグは ADD と同じ
    /// - 変える: self.next, self.lazy, b.full, b.nodes
    pub(crate) fn add<M: Isa>(&mut self, b: &mut Builder<M>, width: B, x: Value, y: Value) -> Value {
        let zero = b.c(M::Word::from(0));
        let (result, flags) = b.add(width, x, y, zero);
        self.set_lazy(b, LazyOp { kind: LazyKind::Add, width, keeps_carry: false }, (x, y), flags);
        result
    }

    /// # 契約
    /// - 前: `x`・`y` は幅に収まる @caller
    /// - 後: `x - y` (幅に切る)。フラグは CMP と同じ
    /// - 変える: self.next, self.lazy, b.full, b.nodes
    pub(crate) fn compare<M: Isa>(&mut self, b: &mut Builder<M>, width: B, x: Value, y: Value) -> Value {
        let zero = b.c(M::Word::from(0));
        let (result, flags) = b.sub(width, x, y, zero);
        self.set_lazy(b, LazyOp { kind: LazyKind::Sub, width, keeps_carry: false }, (x, y), flags);
        result
    }

    /// # 契約
    /// - 前: `op` は AND・OR・XOR、`x`・`y` は幅に収まる @caller
    /// - 後: ビットごとの演算 `op` の結果。フラグは参照実行器の logic と同じ
    /// - 変える: self.next, self.lazy, b.full, b.nodes
    pub(crate) fn logic<M: Isa>(&mut self, b: &mut Builder<M>, op: Bin, width: B, x: Value, y: Value) -> Value {
        let raw = b.bin(op, x, y);
        let (result, flags) = b.logic(width, raw);
        let zero = b.c(M::Word::from(0));
        self.set_lazy(b, LazyOp { kind: LazyKind::Logic, width, keeps_carry: false }, (raw, zero), flags);
        result
    }

    /// 単項演算 `op` の結果を作り、フラグを入れる (INC・DEC は CF を変えない、NOT はフラグを変えない)。
    ///
    /// # 契約
    /// - 前: `x` は幅に収まる @caller
    /// - 後: 参照実行器と同じ結果とフラグ @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.next, self.lazy, b.full, b.nodes
    pub(crate) fn unary<M: Isa>(&mut self, b: &mut Builder<M>, op: Unary, width: B, x: Value) -> Value {
        let zero = b.c(M::Word::from(0));
        let one = b.c(M::Word::from(1));
        let (kind, (result, flags)) = match op {
            Unary::Not => return b.bin_c(Bin::Xor, x, width.cover()),
            Unary::Neg => return self.compare(b, width, zero, x),
            Unary::Inc => (LazyKind::Add, b.add(width, x, one, zero)),
            Unary::Dec => (LazyKind::Sub, b.sub(width, x, one, zero)),
        };
        self.set_lazy(b, LazyOp { kind, width, keeps_carry: true }, (x, one), flags);
        result
    }

    /// LAHF が AH に入れる値。
    ///
    /// # 契約
    /// - 後: 命令の前のフラグの下の 8 ビット (SF・ZF・AF・PF・CF と、常に 1 のビット 1)
    /// - 変える: b.full, b.nodes
    pub(crate) fn low_byte<M: Isa>(&self, b: &mut Builder<M>) -> Value {
        let low = b.bin_n(Bin::And, self.old, Flags::LAHF);
        b.bin_n(Bin::Or, low, 2)
    }

    /// CLC・STC・CMC・CLD・STD。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じに CF か DF だけを変える @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.next, b.full, b.nodes
    pub(crate) fn flag_op<M: Isa>(&mut self, b: &mut Builder<M>, op: FlagOp) {
        let (carry, direction) = (M::Word::from(Flags::CF), M::Word::from(Flags::DF));
        let (bin, mask) = match op {
            FlagOp::Clc => (Bin::And, !carry),
            FlagOp::Cld => (Bin::And, !direction),
            FlagOp::Stc => (Bin::Or, carry),
            FlagOp::Std => (Bin::Or, direction),
            FlagOp::Cmc => (Bin::Xor, carry),
        };
        self.next = b.bin_c(bin, self.old, mask);
    }

    /// LOOP・LOOPE・LOOPNE が、減らした回数 `left` で分岐するか。
    ///
    /// # 契約
    /// - 前: `kind` は JECXZ でない @caller
    /// - 後: `left` が 0 でなく、LOOPE なら ZF が立ち、LOOPNE なら ZF が落ちているか (0 か 1)
    /// - 変える: b.full, b.nodes
    pub(crate) fn loops<M: Isa>(&self, b: &mut Builder<M>, kind: LoopKind, left: Value) -> Value {
        let ended = b.bin_n(Bin::Eq, left, 0);
        let more = b.not1(ended);
        let zf = b.flag(self.old, Flags::ZF);
        match kind {
            LoopKind::Loope => b.bin(Bin::And, more, zf),
            LoopKind::Loopne => {
                let clear = b.not1(zf);
                b.bin(Bin::And, more, clear)
            }
            LoopKind::Loop | LoopKind::Jecxz => more,
        }
    }
}
