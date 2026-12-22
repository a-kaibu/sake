//! 値を作る道具: 一語の演算と、sake-cpu の alu と同じ式のフラグ (幅だけが違う 64 ビットの x86 の alu とも同じ)。
//!
//! フラグの式は sake-cpu の [`sake_cpu::alu`] を一つずつ写したもので、持ち上げの差分試験
//! (参照実行器との比較) が同じ値になることを確かめる。

use alloc::vec::Vec;

use sake_cpu::alu::Cond;
use sake_cpu::{Flags, Part, Reg, Width};

use sake_cpu::inst::Trap;

use crate::ir::{Bin, Effect, EffectId, Input, Lazy, LazyKind, LazyOp, Node, NodeOf, Un, Value, Wide};
use crate::isa::{Isa, Word, X86};

/// 命令の幅。値は幅の中に収まり、上は 0。
pub(crate) trait Breadth: Copy {
    /// ビットの数。
    ///
    /// # 契約
    /// - 後: 一語のビットの数以下の、0 でないビットの数
    ///
    /// 篩型で絞らない: 上限の一語のビットの数は CPU の種類ごとの定数
    #[flux_rs::spec(fn(Self) -> u32)]
    fn bits(self) -> u32;

    /// 覆い (幅の中のビットが全て 1)。
    ///
    /// # 契約
    /// - 後: 幅の中のビットだけが 1 の一語
    fn cover<W: Word>(self) -> W {
        W::MAX.wrapping_shr(W::BITS.wrapping_sub(self.bits()))
    }

    /// 一語の全てか。
    ///
    /// # 契約
    /// - 後: ビットの数が一語のビットの数と等しいか
    fn fills<W: Word>(self) -> bool {
        self.bits() == W::BITS
    }
}

impl Breadth for Width {
    ///
    /// 篩型で絞らない: 幅の表の値
    #[flux_rs::spec(fn(Self) -> u32)]
    fn bits(self) -> u32 {
        self.bits()
    }
}

/// 命令の幅の倍 (狭い割り算の被除数の幅)。
#[derive(Clone, Copy, Debug)]
struct Doubled<B>(B);

impl<B: Breadth> Breadth for Doubled<B> {
    ///
    /// 篩型で絞らない: 幅の表の値の倍
    #[flux_rs::spec(fn(Self) -> u32)]
    fn bits(self) -> u32 {
        self.0.bits().wrapping_mul(2)
    }
}

/// 割り算の値 ([`Builder::divide`])。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Divided {
    /// 幅に切った商。
    pub(crate) quotient: Value,
    /// 幅に切った余り。
    pub(crate) remainder: Value,
    /// 除数が 0 なら 1。
    pub(crate) zero: Value,
    /// 商が幅に収まらなければ 1 (除数が 0 なら意味の無い値)。
    pub(crate) over: Value,
}

/// 作っている途中の値と作用。
#[derive(Debug)]
pub(crate) struct Builder<M: Isa = X86> {
    pub(crate) nodes: Vec<NodeOf<M>>,
    pub(crate) effects: Vec<M::Effect>,
    /// 値か作用の番号が 32 ビットに収まらなくなった (持ち上げる側がその命令を戻して止める)。
    pub(crate) full: bool,
}

/// 作っているブロックの、ある時の終わり ([`Builder::mark`])。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
    nodes: usize,
    effects: usize,
}

/// フラグのビットの位置。
///
/// # 契約
/// - 後: フラグの一つのビット `flag` の位置 (最下位から数えた番号) @flux
#[flux_rs::spec(fn(u32) -> u32{v: v <= 32})]
const fn position(flag: u32) -> u32 {
    flag.trailing_zeros()
}

impl<M: Isa> Default for Builder<M> {
    fn default() -> Builder<M> {
        Builder { nodes: Vec::new(), effects: Vec::new(), full: false }
    }
}

impl<M: Isa> Builder<M> {
    /// # 契約
    /// - 後: `node` を末尾に足し、その値の番号を返す。番号が 32 ビットに収まらなければ `full` を立て、最後の番号を返す (持ち上げる側が命令を戻す)
    /// - 変える: self.full, self.nodes
    pub(crate) fn push(&mut self, node: NodeOf<M>) -> Value {
        let value = Value::at(self.nodes.len());
        self.full |= value.is_none();
        self.nodes.push(node);
        value.unwrap_or(Value(u32::MAX))
    }

    /// 値 `value` を作った、一まとまりの値の演算。
    ///
    /// # 契約
    /// - 拒む: 他の節の値なら `None`
    /// - 後: `value` を作った演算
    pub(crate) fn packed(&self, value: Value) -> Option<M::Lanes> {
        match self.nodes.get(value.index()) {
            Some(Node::Packed(op)) => Some(*op),
            Some(_) | None => None,
        }
    }

    /// `value` の `cover` のビットが全て 1 でなければ抜ける作用を足す。`leave` は、0 でなければ抜ける作用。
    ///
    /// # 契約
    /// - 後: 覆いのビットの一つでも 0 なら抜ける作用
    /// - 変える: self
    ///
    /// 篩型で絞らない: 覆いはどの値でも
    #[flux_rs::spec(fn<F>(&mut Self, Value, _, F) -> ())]
    pub(crate) fn leave_unless<F: FnOnce(Value) -> M::Effect>(&mut self, value: Value, cover: M::Word, leave: F) {
        let held = self.bin_c(Bin::And, value, cover);
        let when = self.bin_c(Bin::Xor, held, cover);
        self.effect(leave(when));
    }

    /// # 契約
    /// - 後: 定数 `value` の値
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: 定数はどの値でもグラフに載る
    #[flux_rs::spec(fn(&mut Self, _) -> Value)]
    pub(crate) fn c(&mut self, value: M::Word) -> Value {
        self.push(Node::Const(value))
    }

    /// # 契約
    /// - 後: `a op b` の値
    /// - 変える: self.full, self.nodes
    pub(crate) fn bin(&mut self, op: Bin, a: Value, b: Value) -> Value {
        self.push(Node::Bin(op, a, b))
    }

    /// 32 ビットの定数 (上は 0) との演算。
    ///
    /// # 契約
    /// - 後: `a op b` (b は 0 で広げた定数) の値
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: 定数はどの値でもグラフに載る
    #[flux_rs::spec(fn(&mut Self, Bin, Value, u32) -> Value)]
    pub(crate) fn bin_n(&mut self, op: Bin, a: Value, b: u32) -> Value {
        self.bin_c(op, a, M::Word::from(b))
    }

    /// 定数との演算。
    ///
    /// # 契約
    /// - 後: `a op b` (b は定数) の値
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: 定数はどの値でもグラフに載る
    #[flux_rs::spec(fn(&mut Self, Bin, Value, _) -> Value)]
    pub(crate) fn bin_c(&mut self, op: Bin, a: Value, b: M::Word) -> Value {
        let b = self.c(b);
        self.bin(op, a, b)
    }

    /// # 契約
    /// - 後: `condition` が 0 でなければ `then`、0 なら `otherwise` の値
    /// - 変える: self.full, self.nodes
    pub(crate) fn select(&mut self, condition: Value, then: Value, otherwise: Value) -> Value {
        self.push(Node::Select(condition, then, otherwise))
    }

    /// 0 か 1 の値の否定。
    ///
    /// # 契約
    /// - 後: 0 か 1 の値 `a` の否定 (`a ^ 1`)
    /// - 変える: self.full, self.nodes
    pub(crate) fn not1(&mut self, a: Value) -> Value {
        self.bin_n(Bin::Xor, a, 1)
    }

    /// ビット `at` (0 か 1)。
    ///
    /// # 契約
    /// - 後: `a` のビット `at` (0 か 1)
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: ビットの位置はどの値でも (シフトは巡回し、31 を越えると 0 か 1 の値は変わるが意味は保つ)
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Value)]
    pub(crate) fn bit(&mut self, a: Value, at: u32) -> Value {
        let shifted = self.bin_n(Bin::Shr, a, at);
        self.bin_n(Bin::And, shifted, 1)
    }

    /// EFLAGS のビット `flag` (0 か 1)。
    ///
    /// # 契約
    /// - 後: EFLAGS の値 `flags` のビット `flag` (0 か 1)
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: ビットの位置はどの値でも (シフトは巡回する)
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Value)]
    pub(crate) fn flag(&mut self, flags: Value, flag: u32) -> Value {
        self.bit(flags, position(flag))
    }

    /// 幅の最上位ビット (0 か 1)。
    ///
    /// # 契約
    /// - 後: `a` の幅 `width` の最上位ビット (0 か 1)
    /// - 変える: self.full, self.nodes
    pub(crate) fn msb(&mut self, width: impl Breadth, a: Value) -> Value {
        self.bit(a, width.bits().saturating_sub(1))
    }

    /// 幅 `width` の値を 32 ビットへ符号拡張する。
    ///
    /// # 契約
    /// - 後: 幅 `width` の `a` を 32 ビットへ符号拡張した値
    /// - 変える: self.full, self.nodes
    pub(crate) fn sign_extend(&mut self, width: impl Breadth, a: Value) -> Value {
        let by = M::Word::BITS.saturating_sub(width.bits());
        let up = self.bin_n(Bin::Shl, a, by);
        self.bin_n(Bin::Sar, up, by)
    }

    /// `(old & !mask) | (value & mask)`。
    ///
    /// # 契約
    /// - 後: `(old & !mask) | (value & mask)` の値
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: 覆うビットはどの並びでも (立たないビットは元のまま)
    #[flux_rs::spec(fn(&mut Self, Value, _, Value) -> Value)]
    pub(crate) fn with(&mut self, old: Value, mask: M::Word, value: Value) -> Value {
        let kept = self.bin_c(Bin::And, old, !mask);
        let new = self.bin_c(Bin::And, value, mask);
        self.bin(Bin::Or, kept, new)
    }

    /// # 契約
    /// - 後: `(a >> at) & mask` の値
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: 位置と覆うビットはどの値でも (シフトは巡回する)
    #[flux_rs::spec(fn(&mut Self, Value, u32, _) -> Value)]
    fn bit_field(&mut self, a: Value, at: u32, mask: M::Word) -> Value {
        let shifted = self.bin_n(Bin::Shr, a, at);
        self.bin_c(Bin::And, shifted, mask)
    }

    /// 値を返す作用 `effect` を末尾に足し、その値を返す。
    ///
    /// # 契約
    /// - 前: `effect` は値を返す作用 (Effect::yields) @caller
    /// - 後: 作用 `effect` を末尾に足し、その値 (`Node::Load(作用の番号)`) を返す
    /// - 変える: self.effects, self.full, self.nodes
    pub(crate) fn yielding(&mut self, effect: M::Effect) -> Value {
        let at = self.effect(effect);
        self.push(Node::Load(at))
    }

    /// 今の終わり。命令を写す前に取り、[`Builder::close`] へ渡す。
    ///
    /// # 契約
    /// - 後: 値と作用の数
    pub(crate) const fn mark(&self) -> Mark {
        Mark { nodes: self.nodes.len(), effects: self.effects.len() }
    }

    /// 終わりが `mark` だった時から写した命令を閉じる: 最後の作用 `last` (書き込み) を足し、次の命令の番地 `next` と、
    /// 足した作用の番号の範囲 (始めと、含まない終わり) を返す。
    ///
    /// # 契約
    /// - 拒む: `next` が無い (持ち上げない命令) か、値か作用の番号が 32 ビットに収まらなくなっていれば `None`
    /// - 後: `next` と、`mark` の時の作用の数と、`last` を足した後の作用の数。`None` なら `mark` の時から足した値と作用を捨てる
    /// - 変える: self.effects, self.full, self.nodes
    ///
    /// 篩型で絞らない: 番号は作用の列の長さを数えるだけ
    #[flux_rs::spec(fn(&mut Self, Mark, Option<Value>, Option<M::Effect>) -> Option<(Value, u32, u32)>)]
    pub(crate) fn close(&mut self, mark: Mark, next: Option<Value>, last: Option<M::Effect>) -> Option<(Value, u32, u32)> {
        if let Some(last) = last {
            self.effect(last);
        }
        let first = u32::try_from(mark.effects).ok();
        let end = u32::try_from(self.effects.len()).ok();
        if let (Some(next), Some(first), Some(end), false) = (next, first, end, self.full) {
            return Some((next, first, end));
        }
        self.nodes.truncate(mark.nodes);
        self.effects.truncate(mark.effects);
        self.full = false;
        None
    }

    /// 作用 `effect` を末尾に足し、その番号を返す (広い読み出しの欄の読み出しが番号で指す)。
    ///
    /// # 契約
    /// - 後: 作用 `effect` を末尾に足し、その番号を返す。番号が 32 ビットに収まらなければ `full` を立て、最後の番号を返す (持ち上げる側が命令を戻す)
    /// - 変える: self.effects, self.full
    ///
    /// 篩型で絞らない: 番号はどの値でも (作用の列の長さを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, _) -> EffectId)]
    pub(crate) fn effect(&mut self, effect: M::Effect) -> EffectId {
        let at = EffectId::at(self.effects.len());
        self.full |= at.is_none();
        self.effects.push(effect);
        at.unwrap_or(EffectId(u32::MAX))
    }

    /// 0 か 1 の値をビット `flag` へ置いた値。
    ///
    /// # 契約
    /// - 後: 0 か 1 の値 `one` をビット `flag` へ置いた値
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: ビットの位置はどの値でも (シフトは巡回する)
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Value)]
    fn place(&mut self, one: Value, flag: u32) -> Value {
        self.bin_n(Bin::Shl, one, position(flag))
    }

    /// 0 か 1 の値の組から、フラグのビットの値を作る。
    ///
    /// # 契約
    /// - 後: 0 か 1 の値とビットの組 `bits` を、それぞれのビットへ置いて合わせた値
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: 組の並びはどの長さでも (順に置いて合わせる)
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
    ///
    /// # 契約
    /// - 後: 幅 `width` の結果 `result` の SF・ZF・PF (0 か 1 の値と、そのビット)
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: 値はグラフのノードの番号で、一つの値の篩型には書けない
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
    /// - 変える: self.full, self.nodes
    pub(crate) fn imul(&mut self, width: impl Breadth, a: Value, b: Value) -> (Value, Value) {
        let (low, _, flags) = self.widening(true, width, a, b);
        (low, flags)
    }

    /// `alu::mul`・`alu::imul` (`signed`) の幅の 2 倍の積: 下位、上位 (どちらも幅に切った値) と STATUS のフラグの値。
    /// CF・OF は積が下位に収まらない (符号なしは上位が 0 でない、符号つきは下位を符号拡張した値と積が違う) ときに
    /// 立ち、他の状態フラグ (未定義) は参照実行器と同じく 0。`a`・`b` は幅 `width` の値 (0 で広げた)。
    ///
    /// # 契約
    /// - 前: `a`・`b` は幅 `width` の値 @caller
    /// - 後: sake-cpu の alu::mul・alu::imul と同じ (積の下位, 積の上位, STATUS のフラグの値)。32 ビットの上位は上位の積 (MulHighU・MulHigh)、狭い幅は 32 ビットの積を幅だけずらす @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    /// - 変える: self.full, self.nodes
    pub(crate) fn widening(&mut self, signed: bool, width: impl Breadth, a: Value, b: Value) -> (Value, Value, Value) {
        let (a, b) = if signed { (self.sign_extend(width, a), self.sign_extend(width, b)) } else { (a, b) };
        let product = self.bin(Bin::Mul, a, b);
        let (high, over) = if width.fills::<M::Word>() {
            let high = self.bin(if signed { Bin::MulHigh } else { Bin::MulHighU }, a, b);
            // 符号つきは上位が下位の符号の続きなら収まる。
            let fits = if signed {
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
            let back = if signed { self.sign_extend(width, low) } else { low };
            let fits = self.bin(Bin::Eq, back, product);
            (high, self.not1(fits))
        };
        let flags = self.compose(&[(over, Flags::CF), (over, Flags::OF)]);
        let low = self.bin_c(Bin::And, product, width.cover());
        (low, high, flags)
    }

    /// `alu::div`・`alu::idiv` (`signed`): 商と余り (#DE の入力では意味の無い値) と、0 で割るか (0 か 1) と、商が
    /// 幅に収まらないか (0 か 1)。`low`・`high`・`divisor` は幅 `width` の値 (0 で広げた)。32 ビットは 64 ビットを
    /// 32 ビットで割る演算 ([`Wide`]) で、狭い幅は被除数が 32 ビットに収まるので 32 ビットの割り算の後で商が幅に
    /// 収まるかを確かめる。
    ///
    /// # 契約
    /// - 前: `low`・`high`・`divisor` は幅 `width` の値 @caller
    /// - 後: sake-cpu の alu::div・alu::idiv と同じ (#DE にならない入力の商と余りを幅に切った値, 除数が 0 なら 1, 商が幅に収まらなければ 1) @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    /// - 変える: self.full, self.nodes
    pub(crate) fn divide(&mut self, signed: bool, width: impl Breadth, low: Value, high: Value, divisor: Value) -> Divided {
        let zero = self.bin_n(Bin::Eq, divisor, 0);
        let (div, rem, over) = if signed { (Wide::DivS, Wide::RemS, Wide::OverS) } else { (Wide::DivU, Wide::RemU, Wide::OverU) };
        let (hi, lo, by) = match (width.fills::<M::Word>(), signed) {
            (true, _) => (high, low, divisor),
            (false, false) => {
                let up = self.bin_n(Bin::Shl, high, width.bits());
                let joined = self.bin(Bin::Or, up, low);
                (self.c(M::Word::from(0)), joined, divisor)
            }
            (false, true) => {
                let up = self.bin_n(Bin::Shl, high, width.bits());
                let joined = self.bin(Bin::Or, up, low);
                // 被除数は幅の 2 倍の符号つき整数 (8 ビットなら 16 ビット)。
                let joined = self.sign_extend(Doubled(width), joined);
                let sign = self.bin_n(Bin::Sar, joined, M::Word::BITS.wrapping_sub(1));
                let by = self.sign_extend(width, divisor);
                (sign, joined, by)
            }
        };
        let quotient = self.push(Node::Wide(div, hi, lo, by));
        let remainder = self.push(Node::Wide(rem, hi, lo, by));
        let wide_over = self.push(Node::Wide(over, hi, lo, by));
        let over = match (width.fills::<M::Word>(), signed) {
            (true, _) => wide_over,
            // 符号なしの狭い幅は 32 ビットでは溢れない。商が幅の最大を超えれば収まらない。
            (false, false) => {
                let mask = self.c(width.cover());
                self.bin(Bin::Ult, mask, quotient)
            }
            // 符号つきの狭い幅: 32 ビットで溢れる (-2^31 / -1) か、商を幅で切って符号を広げ直すと変わる。
            (false, true) => {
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

    /// `alu::bit_scan`: 見つけた位置 (`a` が 0 なら意味の無い値) と、`a` が 0 か (0 か 1) と、STATUS の
    /// フラグの値 (ZF は `a` が 0 のとき立ち、他の状態フラグ (未定義) は参照実行器と同じく 0)。
    ///
    /// # 契約
    /// - 後: sake-cpu の alu::bit_scan と同じ (`a` が 0 でなければ最も下 (`reverse` なら最も上) の 1 のビットの位置, `a` が 0 なら 1, STATUS のフラグの値) @test(bit_scans_keep_the_destination_when_the_source_is_zero) @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    /// - 変える: self.full, self.nodes
    pub(crate) fn bit_scan(&mut self, reverse: bool, width: impl Breadth, a: Value) -> (Value, Value, Value) {
        let a = self.bin_c(Bin::And, a, width.cover());
        let zero = self.bin_n(Bin::Eq, a, 0);
        // 上から探す位置は 31 - (上から続く 0 の数)。0 でない値の数は 0 から 31 なので、31 との排他的和と同じ。
        let found = if reverse {
            let leading = self.push(Node::Un(Un::Clz, a));
            self.bin_n(Bin::Xor, leading, M::Word::BITS.wrapping_sub(1))
        } else {
            self.push(Node::Un(Un::Ctz, a))
        };
        let flags = self.compose(&[(zero, Flags::ZF)]);
        (found, zero, flags)
    }

    /// `alu::add`: 結果と STATUS のフラグの値。`carry` は 0 か 1。
    ///
    /// # 契約
    /// - 後: sake-cpu の alu::add と同じ式の (幅 `width` の結果, STATUS のフラグの値)。`carry` は 0 か 1 @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.full, self.nodes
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
    /// - 変える: self.full, self.nodes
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
    ///
    /// # 契約
    /// - 後: 幅 `width` に切った (`a`, `b`, `(a op b) op carry`)
    /// - 変える: self.full, self.nodes
    fn carried(&mut self, op: Bin, width: impl Breadth, a: Value, b: Value, carry: Value) -> (Value, Value, Value) {
        let a = self.bin_c(Bin::And, a, width.cover());
        let b = self.bin_c(Bin::And, b, width.cover());
        let once = self.bin(op, a, b);
        let twice = self.bin(op, once, carry);
        (a, b, self.bin_c(Bin::And, twice, width.cover()))
    }

    /// `x < y`、または `x = y` で `carry` が 1 (足し算の繰り上がりと引き算の借り)。
    ///
    /// # 契約
    /// - 後: `x < y`、または `x = y` で `carry` が 1 (0 か 1)
    /// - 変える: self.full, self.nodes
    pub(crate) fn below_or_same(&mut self, x: Value, y: Value, carry: Value) -> Value {
        let below = self.bin(Bin::Ult, x, y);
        let same = self.bin(Bin::Eq, x, y);
        let same = self.bin(Bin::And, same, carry);
        self.bin(Bin::Or, below, same)
    }

    /// 足し算・引き算のフラグ: AF は `ab ^ r` の 4 ビット目、OF は `both` の最上位のビット。
    ///
    /// # 契約
    /// - 後: (`r`, 足し算・引き算の STATUS のフラグの値: CF は `cf`、AF は `ab ^ r` のビット 4、OF は `both` の最上位、SF・ZF・PF は `r` から)
    /// - 変える: self.full, self.nodes
    fn arith_flags(&mut self, width: impl Breadth, r: Value, cf: Value, ab: Value, both: Value) -> (Value, Value) {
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
    /// - 変える: self.full, self.nodes
    pub(crate) fn logic(&mut self, width: impl Breadth, result: Value) -> (Value, Value) {
        let r = self.bin_c(Bin::And, result, width.cover());
        let [sf, zf, pf] = self.szp(width, r);
        let flags = self.compose(&[pf, zf, sf]);
        (r, flags)
    }

    /// `alu::shift` の SHL・SHR・SAR (回数 `count` は 1 から 31。0 の場合は呼び出し側が選ぶ)。
    /// 結果と STATUS のフラグの値。
    ///
    /// # 契約
    /// - 後: sake-cpu の alu::shift の SHL・SHR・SAR と同じ式の (結果, STATUS のフラグの値)。`count` が 1 から 31 のときに正しい @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.full, self.nodes
    pub(crate) fn shift(&mut self, op: Shift3, width: impl Breadth, a: Value, count: Value) -> (Value, Value) {
        let bits = self.c(M::Word::from(width.bits()));
        let less = self.bin_n(Bin::Sub, count, 1);
        let (r, cf, of) = match op {
            Shift3::Shl => {
                let shifted = self.bin(Bin::Shl, a, count);
                let r = self.bin_c(Bin::And, shifted, width.cover());
                // 押し出されたビットは a のビット (幅 - 回数)。回数が幅を超えれば 0。
                let at = self.bin(Bin::Sub, bits, count);
                let out = self.bin(Bin::Shr, a, at);
                let out = self.bin_n(Bin::And, out, 1);
                let beyond = self.bin(Bin::Ult, bits, count);
                let zero = self.c(M::Word::from(0));
                let cf = self.select(beyond, zero, out);
                let top = self.msb(width, r);
                let of = self.bin(Bin::Xor, top, cf);
                (r, cf, of)
            }
            Shift3::Shr => {
                let out = self.bin(Bin::Shr, a, less);
                let cf = self.bin_n(Bin::And, out, 1);
                let r = self.bin(Bin::Shr, a, count);
                let of = self.msb(width, a);
                (r, cf, of)
            }
            Shift3::Sar => {
                let wide = self.sign_extend(width, a);
                let out = self.bin(Bin::Sar, wide, less);
                let cf = self.bin_n(Bin::And, out, 1);
                let shifted = self.bin(Bin::Sar, wide, count);
                let r = self.bin_c(Bin::And, shifted, width.cover());
                let of = self.c(M::Word::from(0));
                (r, cf, of)
            }
        };
        let [sf, zf, pf] = self.szp(width, r);
        let flags = self.compose(&[(cf, Flags::CF), pf, zf, sf, (of, Flags::OF)]);
        (r, flags)
    }

    /// 借りなしの SUB/CMP が残した比較条件。EFLAGS の値・遅延記録は変えない。
    ///
    /// # 契約
    /// - 前: lazy が今の EFLAGS を表す @caller
    /// - 拒む: CF を引き継ぐ、SUB でない、または比較以外の条件なら None
    /// - 後: operand の幅で比較し、cond が EFLAGS で成り立つか (0 か 1) を返す @test(sake-wasm::differential compiler::sub_predicates_keep_flags_and_fault_boundaries)
    /// - 変える: self.full, self.nodes
    pub(crate) fn sub_predicate(&mut self, cond: Cond, lazy: Lazy<LazyOp<impl Breadth>>) -> Option<Value> {
        if lazy.op.kind != LazyKind::Sub || lazy.op.keeps_carry {
            return None;
        }
        // CF = a <u b、ZF = a == b、SF xor OF = a <s b。<= は反対向きの < の否定。
        let (op, forward, invert) = match cond {
            Cond::E => (Bin::Eq, true, false),
            Cond::Ne => (Bin::Eq, true, true),
            Cond::B => (Bin::Ult, true, false),
            Cond::Ae => (Bin::Ult, true, true),
            Cond::A => (Bin::Ult, false, false),
            Cond::Be => (Bin::Ult, false, true),
            Cond::L => (Bin::Slt, true, false),
            Cond::Ge => (Bin::Slt, true, true),
            Cond::G => (Bin::Slt, false, false),
            Cond::Le => (Bin::Slt, false, true),
            Cond::O | Cond::No | Cond::S | Cond::Ns | Cond::P | Cond::Np => return None,
        };
        let (a, b) = if forward { (lazy.a, lazy.b) } else { (lazy.b, lazy.a) };
        let width = lazy.op.width;
        let (a, b) = if width.fills::<M::Word>() {
            (a, b)
        } else if op == Bin::Slt {
            (self.sign_extend(width, a), self.sign_extend(width, b))
        } else {
            (self.bin_c(Bin::And, a, width.cover()), self.bin_c(Bin::And, b, width.cover()))
        };
        let predicate = self.bin(op, a, b);
        Some(if invert { self.not1(predicate) } else { predicate })
    }

    /// 条件 (0 か 1)。
    ///
    /// # 契約
    /// - 後: 条件 `cond` が EFLAGS の値 `flags` で成り立つか (0 か 1) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.full, self.nodes
    pub(crate) fn cond(&mut self, cond: Cond, flags: Value) -> Value {
        match cond {
            Cond::O => self.flag(flags, Flags::OF),
            Cond::No => self.flag_clear(flags, Flags::OF),
            Cond::B => self.flag(flags, Flags::CF),
            Cond::Ae => self.flag_clear(flags, Flags::CF),
            Cond::E => self.flag(flags, Flags::ZF),
            Cond::Ne => self.flag_clear(flags, Flags::ZF),
            Cond::S => self.flag(flags, Flags::SF),
            Cond::Ns => self.flag_clear(flags, Flags::SF),
            Cond::P => self.flag(flags, Flags::PF),
            Cond::Np => self.flag_clear(flags, Flags::PF),
            Cond::Be => self.below_or_equal(flags),
            Cond::A => {
                let be = self.below_or_equal(flags);
                self.not1(be)
            }
            Cond::L => self.less(flags),
            Cond::Ge => {
                let less = self.less(flags);
                self.not1(less)
            }
            Cond::Le => self.less_or_equal(flags),
            Cond::G => {
                let le = self.less_or_equal(flags);
                self.not1(le)
            }
        }
    }

    /// # 契約
    /// - 後: EFLAGS の値 `flags` のビット `flag` が 0 か (0 か 1)
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: ビットの位置はどの値でも (シフトは巡回する)
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Value)]
    fn flag_clear(&mut self, flags: Value, flag: u32) -> Value {
        let one = self.flag(flags, flag);
        self.not1(one)
    }

    /// CF = 1 または ZF = 1。
    ///
    /// # 契約
    /// - 後: CF = 1 または ZF = 1 (0 か 1)
    /// - 変える: self.full, self.nodes
    fn below_or_equal(&mut self, flags: Value) -> Value {
        let cf = self.flag(flags, Flags::CF);
        let zf = self.flag(flags, Flags::ZF);
        self.bin(Bin::Or, cf, zf)
    }

    /// SF ≠ OF。
    ///
    /// # 契約
    /// - 後: SF ≠ OF (0 か 1)
    /// - 変える: self.full, self.nodes
    fn less(&mut self, flags: Value) -> Value {
        let sf = self.flag(flags, Flags::SF);
        let of = self.flag(flags, Flags::OF);
        self.bin(Bin::Xor, sf, of)
    }

    /// ZF = 1 または SF ≠ OF。
    ///
    /// # 契約
    /// - 後: ZF = 1 または SF ≠ OF (0 か 1)
    /// - 変える: self.full, self.nodes
    fn less_or_equal(&mut self, flags: Value) -> Value {
        let zf = self.flag(flags, Flags::ZF);
        let less = self.less(flags);
        self.bin(Bin::Or, zf, less)
    }
}

impl Builder {
    /// ブロックの入口のレジスタと EFLAGS の値。
    ///
    /// # 契約
    /// - 後: Reg::ALL の順のレジスタの入力の値と、EFLAGS の入力の値 (この順に足す)
    /// - 変える: self.full, self.nodes
    ///
    /// 篩型で絞らない: 値の番号はグラフの長さで決まり、どの値もありうる
    #[flux_rs::spec(fn(&mut Self) -> ([Value; 8], Value))]
    pub(crate) fn entry(&mut self) -> ([Value; 8], Value) {
        let regs = Reg::ALL.map(|reg| self.push(Node::Input(Input::Reg(reg))));
        (regs, self.push(Node::Input(Input::Flags)))
    }

    /// レジスタの一部 (上位は 0)。
    ///
    /// # 契約
    /// - 後: レジスタの値 `reg` の部分 `part` (上位は 0)
    /// - 変える: self.full, self.nodes
    pub(crate) fn extract(&mut self, reg: Value, part: Part) -> Value {
        match part {
            Part::Low8 => self.bin_c(Bin::And, reg, 0xFF),
            Part::High8 => self.bit_field(reg, 8, 0xFF),
            Part::Low16 => self.bin_c(Bin::And, reg, 0xFFFF),
            Part::Full => reg,
        }
    }

    /// レジスタの一部を書いた値。他の部分は変えない。
    ///
    /// # 契約
    /// - 後: レジスタの値 `reg` の部分 `part` を `value` にした値 (他の部分はそのまま)
    /// - 変える: self.full, self.nodes
    pub(crate) fn insert(&mut self, reg: Value, part: Part, value: Value) -> Value {
        match part {
            Part::Low8 => self.with(reg, 0xFF, value),
            Part::High8 => {
                let low = self.bin_c(Bin::And, value, 0xFF);
                let moved = self.bin_c(Bin::Shl, low, 8);
                self.with(reg, 0xFF00, moved)
            }
            Part::Low16 => self.with(reg, 0xFFFF, value),
            Part::Full => value,
        }
    }

    /// 読み出しの作用と、その値。
    ///
    /// # 契約
    /// - 後: 幅 `width`・番地 `addr` の読み出しの作用を末尾に足し、読んだ値を返す
    /// - 変える: self.effects, self.full, self.nodes
    pub(crate) fn load(&mut self, width: Width, addr: Value) -> Value {
        self.yielding(Effect::Load { width, addr })
    }

    /// 条件 `when` が 0 でなければ命令が例外 `trap` になる作用を足す。
    ///
    /// # 契約
    /// - 後: 作用の表の末尾に、`when` が 0 でなければ例外 `trap` になる作用を足す
    /// - 変える: self.effects, self.full
    pub(crate) fn trap(&mut self, when: Value, trap: Trap) {
        self.effect(Effect::Trap { when, trap });
    }
}

/// 持ち上げるシフト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shift3 {
    Shl,
    Shr,
    Sar,
}
