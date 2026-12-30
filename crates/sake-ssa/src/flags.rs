//! 一つの命令の持ち上げの途中のフラグと、フラグを変える命令の式。32 ビットと 64 ビットの x86 が同じものを使う。
//!
//! フラグは**遅延した形**が通貨: ADD・SUB・論理演算の後は、状態フラグの式を作らず演算と引数だけを覚える
//! ([`Rep::Lazy`])。式を作るのは、使う所 (条件・CF の読み出し・遅延できない書き込みの前の値) で、使う
//! ビットだけをその場で作る。statepoint の EFLAGS の値は、遅延した形があるとき意味を持たない (eval は
//! 形が作る値を使う) ので、覚えた形の前の値を指すだけにする。

use sake_cpu::Flags;
use sake_cpu::alu::Cond;
use sake_cpu::inst::{Alu, Unary};

use crate::build::{Breadth, Builder, Shift3};
use crate::ir::{Bin, Lazy, LazyKind, LazyOp, Value};
use crate::isa::{Isa, Word};

mod control;

/// CF の由来: 遅延した演算 (CF を決めるもの) か、値そのもの (入口の EFLAGS や実体化した値)。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Carry<B> {
    /// 値の CF ビットが正しい (入口の EFLAGS・実体化した値)。
    Value(Value),
    /// 遅延した演算が CF を決める (CF は取り出すときに作る)。
    Op(Lazy<LazyOp<B>>),
}

/// フラグの状態の表し方。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Rep<B> {
    /// 値そのもの (入口・遅延できない書き込みの後)。
    Value(Value),
    /// 遅延した形。`carry` は CF の由来。
    Lazy {
        /// 演算と引数。
        lazy: Lazy<LazyOp<B>>,
        /// CF の由来。
        carry: Carry<B>,
    },
}

/// 幅に切る (一語の幅ならそのまま)。
pub(crate) fn truncated<M: Isa, B: Breadth>(b: &mut Builder<M>, width: B, x: Value) -> Value {
    if width.fills::<M::Word>() { x } else { b.bin_c(Bin::And, x, width.cover()) }
}

/// 遅延した演算の、幅に切った結果 (論理演算は `a` が結果)。
pub(crate) fn lazy_result<M: Isa, B: Breadth>(b: &mut Builder<M>, lazy: Lazy<LazyOp<B>>) -> Value {
    let width = lazy.op.width;
    match lazy.op.kind {
        LazyKind::Logic => truncated::<M, B>(b, width, lazy.a),
        LazyKind::Add => {
            // 足し算・引き算の下位のビットは、幅を越える上位のビットに寄らない (切ってから演算する必要はない)。
            let sum = b.bin(Bin::Add, lazy.a, lazy.b);
            truncated::<M, B>(b, width, sum)
        }
        LazyKind::Sub => {
            let diff = b.bin(Bin::Sub, lazy.a, lazy.b);
            truncated::<M, B>(b, width, diff)
        }
        LazyKind::Adc => {
            let cin = b.flag(lazy.prior, Flags::CF);
            let sum = b.bin(Bin::Add, lazy.a, lazy.b);
            let sum = b.bin(Bin::Add, sum, cin);
            truncated::<M, B>(b, width, sum)
        }
        LazyKind::Sbb => {
            let cin = b.flag(lazy.prior, Flags::CF);
            let diff = b.bin(Bin::Sub, lazy.a, lazy.b);
            let diff = b.bin(Bin::Sub, diff, cin);
            truncated::<M, B>(b, width, diff)
        }
        // シフトの結果はフラグを読まない (回数は引数)。下位のビットは幅を越える上位に寄らない。
        LazyKind::Shl => {
            let shifted = b.bin(Bin::Shl, lazy.a, lazy.b);
            truncated::<M, B>(b, width, shifted)
        }
        LazyKind::Shr => {
            let shifted = b.bin(Bin::Shr, lazy.a, lazy.b);
            truncated::<M, B>(b, width, shifted)
        }
        LazyKind::Sar => {
            let wide = b.sign_extend(width, lazy.a);
            let shifted = b.bin(Bin::Sar, wide, lazy.b);
            truncated::<M, B>(b, width, shifted)
        }
    }
}

/// 遅延した演算の CF (0 か 1)。`current` は命令の前の遅延した形 (CF を残す演算なら、CF はその `prior` が正しい)。
pub(crate) fn carry_bit<M: Isa, B: Breadth>(b: &mut Builder<M>, carry: Carry<B>, current: Lazy<LazyOp<B>>) -> Value {
    match carry {
        Carry::Value(value) => b.flag(value, Flags::CF),
        Carry::Op(_) if current.op.keeps_carry => b.flag(current.prior, Flags::CF),
        Carry::Op(op) => {
            // 幅に切った引数の対 (Logic と Add は両方は要らないので、要る腕で呼ぶ)。
            let pair = |b: &mut Builder<M>| (truncated::<M, B>(b, op.op.width, op.a), truncated::<M, B>(b, op.op.width, op.b));
            match op.op.kind {
                LazyKind::Logic => b.c(M::Word::from(0)),
                LazyKind::Sub => {
                    let (a, bb) = pair(b);
                    b.bin(Bin::Ult, a, bb)
                }
                LazyKind::Add => {
                    let a = truncated::<M, B>(b, op.op.width, op.a);
                    let r = lazy_result::<M, B>(b, op);
                    b.bin(Bin::Ult, r, a)
                }
                LazyKind::Adc => {
                    // a + b + cin の桁上がり: a + b だけの桁上がりか、和が幅の最大値で cin が 1。
                    let (a, bb) = pair(b);
                    let sum = b.bin(Bin::Add, a, bb);
                    let sum = truncated::<M, B>(b, op.op.width, sum);
                    let overflowed = b.bin(Bin::Ult, sum, a);
                    let cin = b.flag(op.prior, Flags::CF);
                    let top = b.bin_c(Bin::Eq, sum, op.op.width.cover());
                    let crept = b.bin(Bin::And, cin, top);
                    b.bin(Bin::Or, overflowed, crept)
                }
                LazyKind::Sbb => {
                    // a - b - cin の借り: a < b か、a == b で cin が 1。
                    let (a, bb) = pair(b);
                    let borrowed = b.bin(Bin::Ult, a, bb);
                    let cin = b.flag(op.prior, Flags::CF);
                    let even = b.bin(Bin::Eq, a, bb);
                    let crept = b.bin(Bin::And, cin, even);
                    b.bin(Bin::Or, borrowed, crept)
                }
                LazyKind::Shl => {
                    // 押し出されたビットは a のビット (幅 - 回数)。回数が幅を超えれば 0。
                    let a = truncated::<M, B>(b, op.op.width, op.a);
                    let bits = b.c(M::Word::from(op.op.width.bits()));
                    let at = b.bin(Bin::Sub, bits, op.b);
                    let out = b.bin(Bin::Shr, a, at);
                    let out = b.bin_n(Bin::And, out, 1);
                    let beyond = b.bin(Bin::Ult, bits, op.b);
                    let zero = b.c(M::Word::from(0));
                    b.select(beyond, zero, out)
                }
                LazyKind::Shr => {
                    // 最後に押し出されたビットは a のビット (回数 - 1)。
                    let a = truncated::<M, B>(b, op.op.width, op.a);
                    let less = b.bin_n(Bin::Sub, op.b, 1);
                    let out = b.bin(Bin::Shr, a, less);
                    b.bin_n(Bin::And, out, 1)
                }
                LazyKind::Sar => {
                    // 符号で広げた値のビット (回数 - 1)。回数が幅を超えれば符号のビット。
                    let wide = b.sign_extend(op.op.width, op.a);
                    let less = b.bin_n(Bin::Sub, op.b, 1);
                    let out = b.bin(Bin::Sar, wide, less);
                    b.bin_n(Bin::And, out, 1)
                }
            }
        }
    }
}

/// 遅延した形のフラグを値にする: 演算の状態フラグの式を作り、決めないビットは前の値から合わせる。
pub(crate) fn materialize_lazy<M: Isa, B: Breadth>(b: &mut Builder<M>, lazy: Lazy<LazyOp<B>>) -> Value {
    let zero = b.c(M::Word::from(0));
    let (_, status) = match lazy.op.kind {
        LazyKind::Add => b.add(lazy.op.width, lazy.a, lazy.b, zero),
        LazyKind::Sub => b.sub(lazy.op.width, lazy.a, lazy.b, zero),
        LazyKind::Logic => b.logic(lazy.op.width, lazy.a),
        LazyKind::Adc => {
            let cin = b.flag(lazy.prior, Flags::CF);
            b.add(lazy.op.width, lazy.a, lazy.b, cin)
        }
        LazyKind::Sbb => {
            let cin = b.flag(lazy.prior, Flags::CF);
            b.sub(lazy.op.width, lazy.a, lazy.b, cin)
        }
        LazyKind::Shl => b.shift(Shift3::Shl, lazy.op.width, lazy.a, lazy.b),
        LazyKind::Shr => b.shift(Shift3::Shr, lazy.op.width, lazy.a, lazy.b),
        LazyKind::Sar => b.shift(Shift3::Sar, lazy.op.width, lazy.a, lazy.b),
    };
    let base = lazy.prior;
    b.with(base, M::Word::from(lazy.op.defines()), status)
}

/// 一つの命令の途中のフラグ。
pub(crate) struct Status<B> {
    /// 命令の前の表し方 (読み出しはこちらを見る)。
    before: Rep<B>,
    /// 今の表し方 (書き込みが変える)。
    rep: Rep<B>,
    /// 状態フラグの外のビットが正しい値。
    env: Value,
    /// CF の由来。
    carry: Carry<B>,
    /// 命令の前の値を実体化したもの (一度だけ作る)。
    materialized: Option<Value>,
}

impl<B: Breadth> Status<B> {
    /// 命令の前の状態が `rep` (状態フラグの外は `env`、CF は `carry`) の、まだ変えていない状態。
    pub(crate) const fn new(rep: Rep<B>, env: Value, carry: Carry<B>) -> Status<B> {
        Status { before: rep, rep, env, carry, materialized: None }
    }

    /// 命令の後の statepoint に置く EFLAGS の値と、遅延した形と、次の命令へ渡す状態。
    /// 遅延した形があるとき、値は形の前の値を指すだけ (意味は形が持つ)。
    ///
    /// # 契約
    /// - 後: 命令の後の statepoint の値 (遅延した形があれば意味を持たない) と、遅延した形と、次の命令の状態 @test(lazy_flags_describe_the_statepoints)
    pub(crate) const fn finish(self) -> (Value, Option<Lazy<LazyOp<B>>>, Rep<B>, Value, Carry<B>) {
        match self.rep {
            Rep::Value(value) => (value, None, self.rep, self.env, self.carry),
            Rep::Lazy { lazy, .. } => (lazy.prior, Some(lazy), self.rep, self.env, self.carry),
        }
    }

    /// 状態フラグの外のビットが正しい値 (DF などを読むのに使う)。
    pub(crate) const fn nonstatus(&self) -> Value {
        self.env
    }

    /// 命令の前の値を実体化したもの (要るときだけ作る)。
    pub(crate) fn materialize<M: Isa>(&mut self, b: &mut Builder<M>) -> Value {
        if let Some(value) = self.materialized {
            return value;
        }
        let value = match self.before {
            Rep::Value(value) => value,
            Rep::Lazy { lazy, .. } => materialize_lazy(b, lazy),
        };
        self.materialized = Some(value);
        value
    }

    /// 命令の前の CF (0 か 1)。
    pub(crate) fn carry_in<M: Isa>(&self, b: &mut Builder<M>) -> Value {
        match self.before {
            Rep::Value(value) => b.flag(value, Flags::CF),
            Rep::Lazy { lazy, carry, .. } => carry_bit(b, carry, lazy),
        }
    }

    /// `mask` のフラグを `value` にする。遅延した形は終わる。
    #[flux_rs::spec(fn<M>(&mut Self, &mut Builder<M>, u32, Value))]
    pub(crate) fn set<M: Isa>(&mut self, b: &mut Builder<M>, mask: u32, value: Value) {
        // mask が状態フラグを全て覆うなら、前の値の状態フラグは要らない: 外のビットは env が正しい。
        let base = if mask & Flags::STATUS == Flags::STATUS {
            self.env
        } else {
            self.materialize::<M>(b)
        };
        let next = b.with(base, M::Word::from(mask), value);
        self.rep = Rep::Value(next);
        self.env = next;
        self.carry = Carry::Value(next);
    }

    /// 遅延した形で表せる演算のフラグを入れる: 式は作らず、演算と引数を覚える。
    ///
    /// # 契約
    /// - 後: 命令の後の状態は遅延した形 `op` (引数 x・y) @test(lazy_flags_describe_the_statepoints)
    fn set_lazy<M: Isa>(&mut self, b: &mut Builder<M>, op: LazyOp<B>, (x, y): (Value, Value)) {
        let env = self.env;
        // 前の値: 演算が決めないビットが正しい値。CF を残す演算は CF のビットを、CF を読む演算 (ADC・SBB) も
        // 入力として正しい値が要るので、由来から取り出して合わせる。
        let masked = b.bin_c(Bin::And, env, !M::Word::from(op.defines()));
        let prior = if op.keeps_carry || matches!(op.kind, LazyKind::Adc | LazyKind::Sbb) {
            let cf = self.carry_in::<M>(b);
            let cleared = b.bin_c(Bin::And, masked, !M::Word::from(Flags::CF));
            b.bin(Bin::Or, cleared, cf)
        } else {
            masked
        };
        let lazy = Lazy { op, a: x, b: y, prior };
        // CF を決める演算は由来をこの演算に、残す演算は由来そのまま。
        if !op.keeps_carry {
            self.carry = Carry::Op(lazy);
        }
        let carry = self.carry;
        self.rep = Rep::Lazy { lazy, carry };
    }

    /// シフトと回転のフラグ: 回数 `count` が 0 なら変わらない。回数が 0 でない定数なら前の値は要らない。
    #[flux_rs::spec(fn<M>(&mut Self, &mut Builder<M>, u32, Value, Value))]
    pub(crate) fn set_if_counted<M: Isa>(&mut self, b: &mut Builder<M>, mask: u32, value: Value, count: Value) {
        let counted = matches!(b.nodes.get(count.index()), Some(crate::ir::Node::Const(k)) if k.low() & 31 != 0);
        if counted {
            self.set::<M>(b, mask, value);
            return;
        }
        let before = self.materialize::<M>(b);
        self.set::<M>(b, mask, value);
        let Rep::Value(changed) = self.rep else { return };
        let none = b.bin_n(Bin::Eq, count, 0);
        let next = b.select(none, before, changed);
        self.rep = Rep::Value(next);
        self.env = next;
        self.carry = Carry::Value(next);
    }

    /// 条件 `cond` が命令の前のフラグで成り立つか (0 か 1)。
    pub(crate) fn cond<M: Isa>(&mut self, b: &mut Builder<M>, cond: Cond) -> Value {
        if let Rep::Lazy { lazy, carry, .. } = self.before
            && let Some(predicate) = crate::build::cond_lazy(b, cond, lazy, carry)
        {
            return predicate;
        }
        let flags = self.materialize::<M>(b);
        b.cond(cond, flags)
    }

    /// 二項演算 `op` の結果 (CMP なら捨てる差) を作り、フラグを入れる。
    ///
    /// # 契約
    /// - 前: `x`・`y` は幅に収まる @caller
    /// - 後: 参照実行器と同じ結果とフラグ @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(crate) fn alu<M: Isa>(&mut self, b: &mut Builder<M>, op: Alu, width: B, x: Value, y: Value) -> Value {
        match op {
            Alu::Add => self.add(b, width, x, y),
            Alu::Sub | Alu::Cmp => self.compare(b, width, x, y),
            Alu::Adc | Alu::Sbb => {
                let carry = self.carry_in::<M>(b);
                let bin = if op == Alu::Adc { Bin::Add } else { Bin::Sub };
                let (_, _, result) = b.carried(bin, width, x, y, carry);
                let kind = if op == Alu::Adc { LazyKind::Adc } else { LazyKind::Sbb };
                self.set_lazy::<M>(b, LazyOp { kind, width, keeps_carry: false }, (x, y));
                result
            }
            Alu::And => self.logic(b, Bin::And, width, x, y),
            Alu::Or => self.logic(b, Bin::Or, width, x, y),
            Alu::Xor => self.logic(b, Bin::Xor, width, x, y),
        }
    }

    /// `x + y` (幅に切る)。フラグは ADD と同じ。
    pub(crate) fn add<M: Isa>(&mut self, b: &mut Builder<M>, width: B, x: Value, y: Value) -> Value {
        let zero = b.c(M::Word::from(0));
        let (_, _, result) = b.carried(Bin::Add, width, x, y, zero);
        self.set_lazy::<M>(b, LazyOp { kind: LazyKind::Add, width, keeps_carry: false }, (x, y));
        result
    }

    /// `x - y` (幅に切る)。フラグは CMP と同じ。
    pub(crate) fn compare<M: Isa>(&mut self, b: &mut Builder<M>, width: B, x: Value, y: Value) -> Value {
        let zero = b.c(M::Word::from(0));
        let (_, _, result) = b.carried(Bin::Sub, width, x, y, zero);
        self.set_lazy::<M>(b, LazyOp { kind: LazyKind::Sub, width, keeps_carry: false }, (x, y));
        result
    }

    /// ビットごとの演算 `op` の結果。フラグは参照実行器の logic と同じ。
    pub(crate) fn logic<M: Isa>(&mut self, b: &mut Builder<M>, op: Bin, width: B, x: Value, y: Value) -> Value {
        let raw = b.bin(op, x, y);
        let result = if width.fills::<M::Word>() { raw } else { b.bin_c(Bin::And, raw, width.cover()) };
        let zero = b.c(M::Word::from(0));
        self.set_lazy::<M>(b, LazyOp { kind: LazyKind::Logic, width, keeps_carry: false }, (raw, zero));
        result
    }

    /// 単項演算 `op` の結果を作り、フラグを入れる (INC・DEC は CF を変えない、NOT はフラグを変えない)。
    ///
    /// # 契約
    /// - 前: `x` は幅に収まる @caller
    /// - 後: 参照実行器と同じ結果とフラグ @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(crate) fn unary<M: Isa>(&mut self, b: &mut Builder<M>, op: Unary, width: B, x: Value) -> Value {
        let zero = b.c(M::Word::from(0));
        let one = b.c(M::Word::from(1));
        let (kind, result) = match op {
            Unary::Not => return b.bin_c(Bin::Xor, x, width.cover()),
            Unary::Neg => return self.compare(b, width, zero, x),
            Unary::Inc => (LazyKind::Add, b.carried(Bin::Add, width, x, one, zero).2),
            Unary::Dec => (LazyKind::Sub, b.carried(Bin::Sub, width, x, one, zero).2),
        };
        self.set_lazy::<M>(b, LazyOp { kind, width, keeps_carry: true }, (x, one));
        result
    }

    /// シフト `op` の結果を作り、フラグを遅延した形で入れる。
    ///
    /// # 契約
    /// - 前: `x` は幅に収まり、回数 `count` は 0 でない (0 ならフラグを変えないので遅延の形にできない) @caller
    /// - 後: 参照実行器と同じ結果とフラグ @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(crate) fn shift_lazy<M: Isa>(&mut self, b: &mut Builder<M>, op: Shift3, width: B, x: Value, count: Value) -> Value {
        let (kind, result) = match op {
            Shift3::Shl => {
                let shifted = b.bin(Bin::Shl, x, count);
                (LazyKind::Shl, truncated::<M, B>(b, width, shifted))
            }
            Shift3::Shr => {
                let shifted = b.bin(Bin::Shr, x, count);
                (LazyKind::Shr, truncated::<M, B>(b, width, shifted))
            }
            Shift3::Sar => {
                let wide = b.sign_extend(width, x);
                let shifted = b.bin(Bin::Sar, wide, count);
                (LazyKind::Sar, truncated::<M, B>(b, width, shifted))
            }
        };
        self.set_lazy::<M>(b, LazyOp { kind, width, keeps_carry: false }, (x, count));
        result
    }
}
