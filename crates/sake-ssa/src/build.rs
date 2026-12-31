//! 値を作る道具: 一語の演算と、sake-cpu の alu と同じ式のフラグ (幅だけが違う 64 ビットの x86 の alu とも同じ)。
//!
//! フラグの式は sake-cpu の [`sake_cpu::alu`] を一つずつ写したもので、持ち上げの差分試験
//! (参照実行器との比較) が同じ値になることを確かめる。

use alloc::vec::Vec;

use sake_cpu::{Part, Reg, Width};

use sake_cpu::inst::Trap;

use sake_num::{Absent, OrAbsent as _};
use crate::ir::{Bin, Effect, EffectId, Input, Node, NodeOf, Value};
use crate::isa::{Isa, Word, X86};

mod values;
mod arith;
mod shift;
pub(crate) use self::shift::{Shift3};
mod cond;
pub(crate) use self::cond::cond_lazy;

#[cfg(test)]
mod tests;

/// 命令の幅。値は幅の中に収まり、上は 0。
pub(crate) trait Breadth: Copy {
    /// ビットの数。
    fn bits(self) -> u32;

    /// 覆い (幅の中のビットが全て 1)。
    fn cover<W: Word>(self) -> W {
        W::MAX.wrapping_shr(W::BITS.wrapping_sub(self.bits()))
    }

    /// 一語の全てか。
    fn fills<W: Word>(self) -> bool {
        self.bits() == W::BITS
    }
}

impl Breadth for Width {
    fn bits(self) -> u32 {
        self.bits()
    }
}

/// 命令の幅の倍 (狭い割り算の被除数の幅)。
#[derive(Clone, Copy, Debug)]
struct Doubled<B>(B);

impl<B: Breadth> Breadth for Doubled<B> {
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

/// 節の索引の欄の数 (2 の冪)。ブロックの値は数十から数百なので、普通のブロックは全て覚えられる。
pub(crate) const SEEN_SLOTS: usize = 256;

/// 覚える値の上限 (欄の 3/4。これ以上は探す回数が増えるので共有を諦める)。
pub(crate) const SEEN_CAP: usize = SEEN_SLOTS / 4 * 3;

/// 作っている途中の値と作用。
#[derive(Debug)]
pub(crate) struct Builder<M: Isa = X86> {
    pub(crate) nodes: Vec<NodeOf<M>>,
    pub(crate) effects: Vec<M::Effect>,
    /// 既に作った純粋な節の索引 (同じ式を命令の読み書きや連続する命令で作り直さない)。
    /// 欄は値の番号 + 1 (0 は空き)。 Builder の中に置くので確保は要らない: いっぱいなら共有を諦めるだけで、
    /// 開番地法の木の表の比較と確保は簡約の時間の半分近くを占めたことがある (simplify/seen.rs)。
    pub(crate) seen: [u32; SEEN_SLOTS],
    /// 覚えた値の数 (欄の 3/4 まで)。
    pub(crate) seen_len: usize,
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
#[flux_rs::spec(fn(u32) -> u32{v: v <= 32})]
const fn position(flag: u32) -> u32 {
    flag.trailing_zeros()
}

impl<M: Isa> Default for Builder<M> {
    fn default() -> Builder<M> {
        Builder { nodes: Vec::new(), effects: Vec::new(), seen: [0; SEEN_SLOTS], seen_len: 0, full: false }
    }
}

impl<M: Isa> Builder<M> {
    /// `node` を末尾に足し、その値の番号を返す。番号が 32 ビットに収まらなければ `full` を立て、最後の番号を返す (持ち上げる側が命令を戻す)。
    pub(crate) fn push(&mut self, node: NodeOf<M>) -> Value {
        let value = Value::at(self.nodes.len());
        self.full |= value.is_none();
        self.nodes.push(node);
        value.absent(Absent::Omitted, Value(u32::MAX))
    }

    /// 純粋な節 (読み出しでない値) を足す。同じ節が既にあればその値を返し、節は足さない。
    /// 欄がいっぱいなら共有せずに足す (欄はブロックごとに捨てる簡単な索引で、成長しない)。
    pub(crate) fn intern(&mut self, node: NodeOf<M>) -> Value {
        let mut at = crate::simplify::seen::Seen::start(node, SEEN_SLOTS - 1);
        loop {
            let slot = self.seen.get(at).copied().absent(Absent::PastEnd, 0);
            if slot == 0 {
                let made = self.push(node);
                if self.seen_len < SEEN_CAP
                    && let Some(place) = self.seen.get_mut(at)
                {
                    *place = made.0.saturating_add(1);
                    self.seen_len = self.seen_len.saturating_add(1);
                }
                return made;
            }
            let value = Value(slot.wrapping_sub(1));
            if self.nodes.get(value.index()) == Some(&node) {
                return value;
            }
            at = at.wrapping_add(1) & (SEEN_SLOTS - 1);
        }
    }

    /// 値 `value` を作った、一まとまりの値の演算。
    pub(crate) fn packed(&self, value: Value) -> Option<M::Lanes> {
        match self.nodes.get(value.index()) {
            Some(Node::Packed(op)) => Some(*op),
            Some(_) | None => None,
        }
    }

    /// `value` の `cover` のビットが全て 1 でなければ抜ける作用を足す。`leave` は、0 でなければ抜ける作用。
    #[flux_rs::spec(fn<F>(&mut Self, Value, _, F) -> ())]
    pub(crate) fn leave_unless<F: FnOnce(Value) -> M::Effect>(&mut self, value: Value, cover: M::Word, leave: F) {
        let held = self.bin_c(Bin::And, value, cover);
        let when = self.bin_c(Bin::Xor, held, cover);
        self.effect(leave(when));
    }

    /// 値を返す作用 `effect` を末尾に足し、その値を返す。
    pub(crate) fn yielding(&mut self, effect: M::Effect) -> Value {
        let at = self.effect(effect);
        self.push(Node::Load(at))
    }

    /// 今の終わり。命令を写す前に取り、[`Builder::close`] へ渡す。
    pub(crate) const fn mark(&self) -> Mark {
        Mark { nodes: self.nodes.len(), effects: self.effects.len() }
    }

    /// 終わりが `mark` だった時から写した命令を閉じる: 最後の作用 `last` (書き込み) を足し、次の命令の番地 `next` と、
    /// 足した作用の番号の範囲 (始めと、含まない終わり) を返す。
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
        // 戻した節を指す欄は残せない。閉じた命令で持ち上げは終わるので欄はもう引かれないが、確かめておく。
        self.seen = [0; SEEN_SLOTS];
        self.seen_len = 0;
        self.full = false;
        None
    }

    /// 作用 `effect` を末尾に足し、その番号を返す (広い読み出しの欄の読み出しが番号で指す)。
    #[flux_rs::spec(fn(&mut Self, _) -> EffectId)]
    pub(crate) fn effect(&mut self, effect: M::Effect) -> EffectId {
        let at = EffectId::at(self.effects.len());
        self.full |= at.is_none();
        self.effects.push(effect);
        at.absent(Absent::Omitted, EffectId(u32::MAX))
    }
}

impl Builder {
    /// ブロックの入口のレジスタと EFLAGS の値。
    #[flux_rs::spec(fn(&mut Self) -> ([Value; 8], Value))]
    pub(crate) fn entry(&mut self) -> ([Value; 8], Value) {
        let regs = Reg::ALL.map(|reg| self.push(Node::Input(Input::Reg(reg))));
        (regs, self.push(Node::Input(Input::Flags)))
    }

    /// レジスタの一部 (上位は 0)。
    pub(crate) fn extract(&mut self, reg: Value, part: Part) -> Value {
        match part {
            Part::Low8 => self.bin_c(Bin::And, reg, 0xFF),
            Part::High8 => self.bit_field(reg, 8, 0xFF),
            Part::Low16 => self.bin_c(Bin::And, reg, 0xFFFF),
            Part::Full => reg,
        }
    }

    /// レジスタの一部を書いた値。他の部分は変えない。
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
    pub(crate) fn load(&mut self, width: Width, addr: Value) -> Value {
        self.yielding(Effect::Load { width, addr })
    }

    /// 条件 `when` が 0 でなければ命令が例外 `trap` になる作用を足す。
    pub(crate) fn trap(&mut self, when: Value, trap: Trap) {
        self.effect(Effect::Trap { when, trap });
    }
}
