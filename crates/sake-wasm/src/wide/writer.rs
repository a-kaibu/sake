//! 64 ビットのブロックの本体を書き出す道具 ([`super::module`] が順に呼ぶ)。

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::{Bin, Block, Kind, Lazy, Node, NodeOf, Step, Un, V128, Value, Wide};
use sake_ssa::isa::{Entry, LazyFlags, Statepoint, Word};
use wasm_encoder::{BlockType, Instruction};

use super::places::{Places, REGION, STATUS, TLB};
use super::{Act, Data, FLAGS, Far, Target, abi, fast, keeps, stays, uses};
use crate::abi::{Code, Stored};
use crate::body::Body;
use crate::divide::Stack;
use crate::emit::at;
use crate::plan::{DONE, alloc_flags, if_repeating, next_round, pending, reach};

/// 関数の番号 (import の順)。
pub(super) const LOAD: u32 = 0;
pub(super) const STORE: u32 = 1;
pub(super) const COMPUTE: u32 = 2;
const CHAIN: u32 = 3;
pub(super) const RUN: u32 = 4;

/// 周を繰り返した後の、周の入口のフラグの置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Closing<O> {
    /// 周はフラグを変えない (か、周を繰り返さない)。記憶のまま。
    Kept,
    /// 演算が全ての状態フラグを決め、誰も周の入口のフラグを読まない。引数を二つの局所変数に置く。
    Lazy(Lazy<O>),
    /// 値を入口のフラグの局所変数に置く。
    Value(Value),
}

/// ブロックの本体を書き出す途中の状態。
pub(super) struct Writer<'a, M: Target> {
    pub(super) block: &'a Block<M>,
    pub(super) places: Places,
    pub(super) code: Body,
    /// 本筋で計算した値。
    pub(super) done: Vec<bool>,
    /// 本筋で計算する値の番号を、決まる時の順に並べたもの。
    pub(super) order: Vec<usize>,
    /// [`Writer::order`] のうち、次に見る位置。
    pub(super) next: usize,
    /// 使う所で式のまま書く値。
    pub(super) inline: Vec<bool>,
    /// 作用の番号ごとの、その値の番号。
    pub(super) loaded: Vec<Option<usize>>,
    /// 欄ごとに、最後の statepoint が入口の値のまま残すか (周を繰り返さなければ全て真)。
    pub(super) kept: Vec<bool>,
    /// 周を繰り返す道を作るか。
    pub(super) loops: bool,
    pub(super) closing: Closing<M::LazyOp>,
}

/// 演算 `op` の Wasm の命令。引数は二つとも i64 で、比較は i32 を、他は i64 を積む。
///
/// # 契約
/// - 拒む: 上位の積なら `None` ([`Far`] で計算する)
/// - 後: 演算の命令 (シフトの量は下位 6 ビット)
const fn bin(op: Bin) -> Option<Instruction<'static>> {
    match op {
        Bin::Add => Some(Instruction::I64Add),
        Bin::Sub => Some(Instruction::I64Sub),
        Bin::And => Some(Instruction::I64And),
        Bin::Or => Some(Instruction::I64Or),
        Bin::Xor => Some(Instruction::I64Xor),
        Bin::Shl => Some(Instruction::I64Shl),
        Bin::Shr => Some(Instruction::I64ShrU),
        Bin::Sar => Some(Instruction::I64ShrS),
        Bin::Mul => Some(Instruction::I64Mul),
        Bin::Eq => Some(Instruction::I64Eq),
        Bin::Ult => Some(Instruction::I64LtU),
        Bin::Slt => Some(Instruction::I64LtS),
        Bin::MulHigh | Bin::MulHighU => None,
    }
}

impl<M: Target> Stack for Writer<'_, M> {
    fn value(&mut self, value: Value) {
        Writer::value(self, value);
    }

    fn op(&mut self, instruction: Instruction<'static>) {
        Writer::op(self, instruction);
    }
}

impl<M: Target> Writer<'_, M> {
    /// # 契約
    /// - 後: 命令 `instruction` を末尾へ足す
    /// - 変える: self
    pub(super) fn op(&mut self, instruction: Instruction<'static>) {
        self.code.push(instruction);
    }

    /// 値 `value` の局所変数 (入口の値は入口の局所変数)。割り当てに無い値の番号は、module の検査が拒む。
    ///
    /// # 契約
    /// - 後: 割り当ての局所変数
    ///
    /// 篩型で絞らない: 局所変数の番号は割り当てで決まる
    #[flux_rs::spec(fn(&Self, Value) -> u32)]
    fn local(&self, value: Value) -> u32 {
        self.places.value(value).unwrap_or(u32::MAX)
    }

    /// 入口の状態 `input` の局所変数。割り当てに無い番号は、module の検査が拒む。
    ///
    /// # 契約
    /// - 後: 割り当ての局所変数
    ///
    /// 篩型で絞らない: 局所変数の番号は割り当てで決まる
    #[flux_rs::spec(fn(&Self, M::Input) -> u32)]
    fn entry_local(&self, input: M::Input) -> u32 {
        self.places.entry(M::slot(input)).unwrap_or(u32::MAX)
    }

    /// 入口の状態 `input` の欄へ、スタックの上の (番地 0, 値) の値を書く。
    ///
    /// # 契約
    /// - 後: 欄の種類の書き込みの命令を足す
    /// - 変える: self
    fn store_slot(&mut self, input: M::Input) {
        let offset = abi::slot(M::slot(input));
        self.op(match input.kind() {
            Kind::Word => Instruction::I64Store(at(offset, 3)),
            Kind::Vector => Instruction::V128Store(at(offset, 4)),
        });
    }

    /// 入口の状態 `input` の局所変数を、その欄へ書く。
    ///
    /// # 契約
    /// - 後: 欄が局所変数の値になる命令を足す
    /// - 変える: self
    fn store_entry_local(&mut self, input: M::Input) {
        let local = self.entry_local(input);
        self.op(Instruction::I32Const(0));
        self.op(Instruction::LocalGet(local));
        self.store_slot(input);
    }

    /// 入口: 使う入口の状態を局所変数へ読み、フラグを読むブロックなら遅延したフラグを作って記憶へ戻す。
    ///
    /// # 契約
    /// - 後: 表と領域の先頭と、入口の状態 `entries` の局所変数を置く命令を足す。`reads_flags` なら、記憶のフラグは遅延していない形になる
    /// - 変える: self
    ///
    /// 篩型で絞らない: 入口の状態はどれでも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, &[M::Input], bool) -> ())]
    pub(super) fn begin(&mut self, entries: &[M::Input], reads_flags: bool) {
        if !self.block.effects.is_empty() {
            for (local, offset) in [(TLB, abi::TLB_BASE), (REGION, abi::REGION_BASE)] {
                self.op(Instruction::I32Const(0));
                self.op(Instruction::I32Load(at(offset, 2)));
                self.op(Instruction::LocalSet(local));
            }
        }
        for input in entries {
            let offset = abi::slot(M::slot(*input));
            self.op(Instruction::I32Const(0));
            self.op(match input.kind() {
                Kind::Word => Instruction::I64Load(at(offset, 3)),
                Kind::Vector => Instruction::V128Load(at(offset, 4)),
            });
            let local = self.entry_local(*input);
            self.op(Instruction::LocalSet(local));
        }
        if reads_flags {
            let flags = self.entry_local(M::Input::FLAGS);
            self.op(Instruction::I32Const(0));
            self.op(Instruction::I32Load(at(abi::LAZY_OP, 2)));
            self.op(Instruction::LocalTee(STATUS));
            self.op(Instruction::If(BlockType::Empty));
            self.op(Instruction::LocalGet(STATUS));
            self.op(Instruction::I32Const(FLAGS.cast_signed()));
            self.op(Instruction::I32Add);
            for offset in [abi::LAZY_A, abi::LAZY_B] {
                self.op(Instruction::I32Const(0));
                self.op(Instruction::I64Load(at(offset, 3)));
            }
            self.op(Instruction::LocalGet(flags));
            self.op(Instruction::Call(COMPUTE));
            self.op(Instruction::LocalSet(flags));
            self.store_flags_local();
            self.op(Instruction::End);
        }
    }

    /// 入口のフラグの局所変数を、遅延していない形で記憶へ書く。
    ///
    /// # 契約
    /// - 後: 記憶のフラグの欄が入口のフラグの局所変数の値で、遅延していない形にする命令を足す
    /// - 変える: self
    fn store_flags_local(&mut self) {
        self.store_entry_local(M::Input::FLAGS);
        self.store_lazy_op(0);
    }

    /// 遅延したフラグの演算の番号 `code` (0 なら遅延していない) を記憶へ書く。
    ///
    /// # 契約
    /// - 後: 番号を記憶へ書く命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn store_lazy_op(&mut self, code: u32) {
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I32Const(code.cast_signed()));
        self.op(Instruction::I32Store(at(abi::LAZY_OP, 2)));
    }

    /// 記憶の `offset` へ値 `value` を書く。
    ///
    /// # 契約
    /// - 前: 値 `value` は計算してあるか式のまま書く値 @caller
    /// - 後: 記憶の `offset` へ値 `value` を書く命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Value) -> ())]
    fn store_word(&mut self, offset: u32, value: Value) {
        self.op(Instruction::I32Const(0));
        self.value(value);
        self.op(Instruction::I64Store(at(offset, 3)));
    }

    /// 値 `value` (一語なら i64、128 ビットなら v128) をスタックに積む: 局所変数に置く値はその局所変数を読み、式のまま書く値はその式を書く。
    ///
    /// # 契約
    /// - 前: 値 `value` が式のまま書く値でなければ計算してある @caller
    /// - 後: 値 `value` を積む命令を足す
    /// - 変える: self
    pub(super) fn value(&mut self, value: Value) {
        if self.inline.get(value.index()).copied().unwrap_or(false)
            && let Some(node) = self.block.node(value)
        {
            self.expression(node, value);
        } else {
            let local = self.local(value);
            self.op(Instruction::LocalGet(local));
        }
    }

    /// 値 `value` が 0 でないかの i32 をスタックに積む。使う所で書く比較は、広げずにそのまま使う。
    ///
    /// # 契約
    /// - 前: 値 `value` が式のまま書く値でなければ計算してある @caller
    /// - 後: 値が 0 でなければ 0 でない i32 を積む命令を足す
    /// - 変える: self
    fn truth(&mut self, value: Value) {
        if self.inline.get(value.index()).copied().unwrap_or(false)
            && let Some(Node::Bin(op @ (Bin::Eq | Bin::Ult | Bin::Slt), a, b)) = self.block.node(value)
            && let Some(instruction) = bin(op)
        {
            self.value(a);
            self.value(b);
            self.op(instruction);
            return;
        }
        self.value(value);
        self.op(Instruction::I64Const(0));
        self.op(Instruction::I64Ne);
    }

    /// 値 `value` の定義 `node` の式をスタックに積む (使う値は計算してある)。
    ///
    /// # 契約
    /// - 前: `node` が使う値は計算してある @caller
    /// - 後: 値を積む命令を足す (読み出しの値は作用が書いた局所変数)
    /// - 変える: self
    fn expression(&mut self, node: NodeOf<M>, value: Value) {
        match node {
            Node::Const(k) => self.op(Instruction::I64Const(k.long().cast_signed())),
            Node::Input(_) | Node::Load(_) => {
                let local = self.local(value);
                self.op(Instruction::LocalGet(local));
            }
            Node::Bin(op, a, b) => match bin(op) {
                Some(instruction) => {
                    self.value(a);
                    self.value(b);
                    self.op(instruction);
                    if matches!(op, Bin::Eq | Bin::Ult | Bin::Slt) {
                        self.op(Instruction::I64ExtendI32U);
                    }
                }
                None => self.far(if op == Bin::MulHigh { Far::MulHigh } else { Far::MulHighU }, a, b, None),
            },
            Node::Un(op, a) => {
                self.value(a);
                self.op(match op {
                    Un::Ctz => Instruction::I64Ctz,
                    Un::Clz => Instruction::I64Clz,
                });
            }
            Node::Select(c, a, b) => {
                self.value(a);
                self.value(b);
                self.truth(c);
                self.op(Instruction::Select);
            }
            Node::Wide(op, hi, lo, divisor) => self.wide(op, hi, lo, divisor),
            Node::Packed(op) => self.packed(M::packed(op)),
        }
    }

    /// `env.compute` で演算 `op` を計算する。
    ///
    /// # 契約
    /// - 前: 引数は計算してある @caller
    /// - 後: 演算の答えの i64 を積む命令を足す (`c` が無ければ 0)
    /// - 変える: self
    fn far(&mut self, op: Far, a: Value, b: Value, c: Option<Value>) {
        self.op(Instruction::I32Const(op.code().cast_signed()));
        self.value(a);
        self.value(b);
        match c {
            Some(c) => self.value(c),
            None => self.op(Instruction::I64Const(0)),
        }
        self.op(Instruction::Call(COMPUTE));
    }

    /// 値 `value` が定数 `k` か。
    ///
    /// # 契約
    /// - 後: 値の定義が定数 `k` なら真
    ///
    /// 篩型で絞らない: 定数はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, Value, u32) -> bool)]
    fn is_const(&self, value: Value, k: u32) -> bool {
        matches!(self.block.node(value), Some(Node::Const(c)) if c.long() == u64::from(k))
    }

    /// 二語 `hi:lo` を `divisor` で割る演算。上位が 0 の符号なしの割り算と、上位が下位の符号の広がりの符号つきの割り算は、Wasm の
    /// 一語の割り算で計算する (コンパイラの出す割り算はこの二つ)。
    ///
    /// # 契約
    /// - 前: 引数は計算してある @caller
    /// - 後: `op` の値の i64 を積む命令を足す
    /// - 変える: self
    fn wide(&mut self, op: Wide, hi: Value, lo: Value, divisor: Value) {
        let one_word = match op {
            Wide::DivU | Wide::RemU | Wide::OverU => self.is_const(hi, 0),
            Wide::DivS | Wide::RemS | Wide::OverS => matches!(self.block.node(hi), Some(Node::Bin(Bin::Sar, of, by)) if of == lo && self.is_const(by, 63)),
        };
        if one_word {
            crate::divide::word(self, op, lo, divisor);
        } else {
            self.far(Far::Wide(op), hi, lo, Some(divisor));
        }
    }

    /// 値 `at` を局所変数へ計算する (使う値は計算してある)。入口の値・読み出しの値・式のまま書く値は何もしない。
    ///
    /// # 契約
    /// - 前: 値 `at` が使う値は計算してある @caller
    /// - 後: 値 `at` を局所変数へ計算する命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (外なら何もしない)
    #[flux_rs::spec(fn(&mut Self, usize) -> ())]
    fn compute(&mut self, at: usize) {
        let (Some(value), Some(node)) = (Value::at(at), self.block.node_at(at)) else { return };
        if matches!(node, Node::Load(_) | Node::Input(_)) || self.inline.get(at).copied().unwrap_or(false) {
            return;
        }
        self.expression(node, value);
        let local = self.local(value);
        self.op(Instruction::LocalSet(local));
    }

    /// 本筋の値のうち、時 `time` までに決まるものを、決まる時の順に一度ずつ計算する。
    ///
    /// # 契約
    /// - 後: 時 `time` までに決まる本筋の値を計算する命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (並べるだけ)
    #[flux_rs::spec(fn(&mut Self, &[u32], u32) -> ())]
    pub(super) fn advance(&mut self, times: &[u32], time: u32) {
        while let Some(at) = self.order.get(self.next).copied() {
            if times.get(at).is_none_or(|t| *t > time) {
                break;
            }
            self.next = self.next.saturating_add(1);
            self.compute(at);
            if let Some(slot) = self.done.get_mut(at) {
                *slot = true;
            }
        }
    }

    /// 命令 `step` の作用 `k`。命令の前の状態は `before` (無ければ周の入口)、その命令は `index` 番目。
    ///
    /// # 契約
    /// - 前: 作用が使う値は計算してある @caller
    /// - 拒む: 作用の番号が外なら `None`
    /// - 後: 作用を速い経路で、外れたら import で行う命令を足す。完了しなければ命令の前の状態で Interpret、命令のバイトを書き換えたら命令の後の状態で Next
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (外なら拒む)
    #[flux_rs::spec(fn(&mut Self, usize, Option<&Step<M>>, u32, &Step<M>) -> Option<()>)]
    pub(super) fn effect(&mut self, k: usize, before: Option<&Step<M>>, index: u32, step: &Step<M>) -> Option<()> {
        match M::act(self.block.effect(k)?) {
            Act::Load { size, addr } => self.read(k, fast::Read::Word(size), addr, before, index),
            Act::LoadVector { addr } => self.read(k, fast::Read::Vector, addr, before, index),
            Act::Store { addr, data, when } => {
                if let Some(when) = when {
                    self.truth(when);
                    self.op(Instruction::If(BlockType::Empty));
                }
                self.write(addr, data, before, index, step);
                if when.is_some() {
                    self.op(Instruction::End);
                }
            }
            Act::Leave { when } => {
                self.truth(when);
                self.leave_if(before, index);
            }
        }
        Some(())
    }

    /// import へ渡す番地。
    ///
    /// # 契約
    /// - 前: `addr` は番地の i64 の局所変数 @caller
    /// - 後: `addr` の値を積む命令。札を使わない CPU では、上の 8 ビットをビット 55 と同じにした値 (利用者の番地なら札を除いたもの。ビット 55 が 1 の番地は、どちらでも利用者の番地でない) @test(tagged_arm64_addresses_stay_in_the_block)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数の番号の確かさは呼ぶ側の責任
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn bus_address(&mut self, addr: u32) {
        self.op(Instruction::LocalGet(addr));
        if M::TAGS {
            for shift in [Instruction::I64Shl, Instruction::I64ShrS] {
                self.op(Instruction::I64Const(8));
                self.op(shift);
            }
        }
    }

    /// 作用 `k` の読み出し。命令の前の状態は `before` (無ければ周の入口)、その命令は `index` 番目。
    ///
    /// # 契約
    /// - 前: `addr` の値は計算してある @caller
    /// - 後: 速い経路で、外れたら import で読んで値の局所変数へ置く (使わない値は捨てる) 命令を足す。完了しなければ命令の前の状態で Interpret
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, usize, fast::Read, Value, Option<&Step<M>>, u32) -> ())]
    fn read(&mut self, k: usize, read: fast::Read, addr: Value, before: Option<&Step<M>>, index: u32) {
        let addr = self.local(addr);
        let access = fast::Access::Load(read);
        fast::open(&mut self.code, access, addr);
        self.bus_address(addr);
        self.op(Instruction::I32Const(access.bytes().cast_signed()));
        self.op(Instruction::Call(LOAD));
        self.leave_if(before, index);
        self.op(Instruction::I32Const(0));
        self.op(fast::load(read, at(abi::SCRATCH, 0)));
        self.op(Instruction::End);
        self.op(match self.loaded.get(k).copied().flatten().and_then(Value::at).and_then(|value| self.places.value(value)) {
            Some(local) => Instruction::LocalSet(local),
            None => Instruction::Drop,
        });
    }

    /// 命令 `step` の書き込み。命令の前の状態は `before` (無ければ周の入口)、その命令は `index` 番目。
    ///
    /// # 契約
    /// - 前: `addr` と `data` の値は計算してある @caller
    /// - 後: 速い経路で、外れたら import で書く命令を足す。完了しなければ命令の前の状態で Interpret、命令のバイトを書き換えたら命令の後の状態で Next
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Value, Data, Option<&Step<M>>, u32, &Step<M>) -> ())]
    fn write(&mut self, addr: Value, data: Data, before: Option<&Step<M>>, index: u32, step: &Step<M>) {
        let addr = self.local(addr);
        let access = match data {
            Data::One(size, value) => fast::Access::Store(size, self.local(value)),
            Data::Two([low, high]) => fast::Access::StorePair([self.local(low), self.local(high)]),
            Data::Vector(V128(value)) => fast::Access::StoreVector(self.local(value)),
            Data::Pair([V128(low), V128(high)]) => fast::Access::StoreVectors([self.local(low), self.local(high)]),
        };
        fast::open(&mut self.code, access, addr);
        let mut stage = |value: u32, instruction: Instruction<'static>| {
            self.op(Instruction::I32Const(0));
            self.op(Instruction::LocalGet(value));
            self.op(instruction);
        };
        match access {
            fast::Access::Store(size, value) => stage(value, fast::store(size, at(abi::SCRATCH, 0))),
            fast::Access::StorePair([low, high]) => {
                stage(low, Instruction::I64Store(at(abi::SCRATCH, 3)));
                stage(high, Instruction::I64Store(at(abi::SCRATCH.saturating_add(8), 3)));
            }
            fast::Access::StoreVector(value) => stage(value, Instruction::V128Store(at(abi::SCRATCH, 4))),
            fast::Access::StoreVectors([low, high]) => {
                stage(low, Instruction::V128Store(at(abi::SCRATCH, 4)));
                stage(high, Instruction::V128Store(at(abi::SCRATCH.saturating_add(16), 4)));
            }
            fast::Access::Load(_) => {}
        }
        self.bus_address(addr);
        self.op(Instruction::I32Const(access.bytes().cast_signed()));
        self.op(Instruction::Call(STORE));
        self.op(Instruction::LocalTee(STATUS));
        self.op(Instruction::I32Const(Stored::Fault.number()));
        self.op(Instruction::I32Eq);
        self.leave_if(before, index);
        self.op(Instruction::LocalGet(STATUS));
        self.op(Instruction::I32Const(Stored::Code.number()));
        self.op(Instruction::I32Eq);
        self.op(Instruction::If(BlockType::Empty));
        self.exit(Some(step), index.saturating_add(1), Code::Next);
        self.op(Instruction::End);
        self.op(Instruction::End);
    }

    /// スタックの上の i32 が 0 でなければ、命令の前の状態で抜ける。
    ///
    /// # 契約
    /// - 後: スタックの上の i32 が 0 でなければ `before` の状態 (無ければ周の入口) と命令の数 `steps` で Interpret を返す命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Option<&Step<M>>, u32) -> ())]
    fn leave_if(&mut self, before: Option<&Step<M>>, steps: u32) {
        self.op(Instruction::If(BlockType::Empty));
        self.exit(before, steps, Code::Interpret);
        self.op(Instruction::End);
    }

    /// 命令 `step` の後の状態 (`None` なら周の入口の状態) を記憶へ書き、前の周までの命令の数と `steps` の和を足して、`code` を返す。
    ///
    /// # 契約
    /// - 後: 状態を記憶へ書いて返る命令を足す。本筋でまだ計算していない値はここで計算する
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Option<&Step<M>>, u32, Code) -> ())]
    pub(super) fn exit(&mut self, step: Option<&Step<M>>, steps: u32, code: Code) {
        self.settle(step, steps);
        self.op(Instruction::I32Const(code.number()));
        self.op(Instruction::Return);
    }

    /// ブロックの終わりまで実行した状態を記憶へ書き、残りの実行量で次の番地のブロックへ移る ([`crate::chain`])。
    ///
    /// # 契約
    /// - 前: 前の周までの命令の数と `steps` の和は実行量を超えない @caller
    /// - 後: 最後の命令 `last` の後の状態と命令の数を記憶へ書き、`env.chain(残りの実行量, 次の番地)` を末尾呼び出しする命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, &Step<M>, u32) -> ())]
    pub(super) fn depart(&mut self, last: &Step<M>, steps: u32) {
        self.settle(Some(last), steps);
        self.op(Instruction::LocalGet(0));
        self.op(Instruction::I64Const(i64::from(steps)));
        self.op(Instruction::I64Sub);
        if self.loops {
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Sub);
        }
        self.value(last.after().next());
        self.op(Instruction::ReturnCall(CHAIN));
    }

    /// 命令 `step` の後の状態 (`None` なら周の入口の状態) と、実行した命令の数を記憶へ書く。
    ///
    /// # 契約
    /// - 後: 状態を記憶へ書き、命令の数の欄へ前の周までの数と `steps` の和を足す命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Option<&Step<M>>, u32) -> ())]
    fn settle(&mut self, step: Option<&Step<M>>, steps: u32) {
        match step {
            Some(step) => self.store_state(step),
            None => self.store_entry(),
        }
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I64Load(at(abi::STEPS, 3)));
        self.op(Instruction::I64Const(i64::from(steps)));
        self.op(Instruction::I64Add);
        if self.loops {
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Add);
        }
        self.op(Instruction::I64Store(at(abi::STEPS, 3)));
    }

    /// 周の入口の状態を記憶へ書く。
    ///
    /// # 契約
    /// - 後: 周が変える欄を入口の局所変数から、次の番地にブロックの先頭を、周が変えたフラグを書く命令を足す
    /// - 変える: self
    fn store_entry(&mut self) {
        for input in M::Input::all() {
            if !keeps::<M>(&self.kept, input) {
                self.store_entry_local(input);
            }
        }
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I64Const(self.block.start().long().cast_signed()));
        self.op(Instruction::I64Store(at(abi::NEXT, 3)));
        self.store_closing();
    }

    /// 周を繰り返した後なら、周の入口のフラグを記憶へ書く (繰り返す前は記憶のままで正しい)。
    ///
    /// # 契約
    /// - 後: 前の周があれば、その最後のフラグを [`Closing`] の形で書く命令を足す
    /// - 変える: self
    fn store_closing(&mut self) {
        if self.closing == Closing::Kept {
            return;
        }
        self.op(Instruction::LocalGet(DONE));
        self.op(Instruction::I64Eqz);
        self.op(Instruction::I32Eqz);
        self.op(Instruction::If(BlockType::Empty));
        match self.closing {
            Closing::Kept => {}
            Closing::Value(_) => self.store_flags_local(),
            Closing::Lazy(lazy) => {
                self.store_lazy_op(lazy.op.code());
                for (local, offset) in self.places.closing.into_iter().zip([abi::LAZY_A, abi::LAZY_B]) {
                    self.op(Instruction::I32Const(0));
                    self.op(Instruction::LocalGet(local));
                    self.op(Instruction::I64Store(at(offset, 3)));
                }
            }
        }
        self.op(Instruction::End);
    }

    /// 命令 `step` の後の状態を記憶へ書く。
    ///
    /// # 契約
    /// - 後: 要る値を計算し、記憶と違いうる欄・次の番地・フラグ (flags_write の形) を書く命令を足す
    /// - 変える: self
    fn store_state(&mut self, step: &Step<M>) {
        let mut need = alloc_flags(self.block.nodes.len());
        let top = reach(self.block, uses(self.block, &self.kept, step).into_iter(), &mut need);
        for at in 0..=top {
            if pending(&need, &self.done, at) {
                self.compute(at);
            }
        }
        for (input, value) in M::outs(step.after()) {
            if !stays(self.block, &self.kept, input, value) {
                self.op(Instruction::I32Const(0));
                self.value(value);
                self.store_slot(input);
            }
        }
        self.store_word(abi::NEXT, step.after().next());
        let flags = abi::slot(M::slot(M::Input::FLAGS));
        match flags_write(self.block, step) {
            FlagsWrite::Unchanged => self.store_closing(),
            FlagsWrite::Lazy(lazy) => {
                if writes_prior(self.block, lazy) {
                    self.store_word(flags, lazy.prior);
                } else if matches!(self.closing, Closing::Value(_)) {
                    // 演算の決めないビットは周の入口と同じだが、記憶の欄は前の周の前の値かもしれない。
                    self.store_entry_local(M::Input::FLAGS);
                }
                self.store_lazy_op(lazy.op.code());
                self.store_word(abi::LAZY_A, lazy.a);
                self.store_word(abi::LAZY_B, lazy.b);
            }
            FlagsWrite::Value(value) => {
                self.store_word(flags, value);
                self.store_lazy_op(0);
            }
        }
    }

    /// 次の番地がブロックの先頭で、もう一周の実行量が残っていれば、周の入口を最後の命令の後の状態にして先頭へ戻る。
    ///
    /// # 契約
    /// - 前: 最後の命令の後の状態の値は本筋で計算してある @caller
    /// - 後: 条件が成り立てば loop の先頭へ戻る命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, &Step<M>, u32) -> ())]
    pub(super) fn again(&mut self, last: &Step<M>, count: u32) {
        self.value(last.after().next());
        self.op(Instruction::I64Const(self.block.start().long().cast_signed()));
        self.op(Instruction::I64Eq);
        if_repeating(self, count);
        // 値は別の欄の入口の局所変数のこともある (XCHG など) ので、全て積んでから逆の順に写す。
        let mut moves: Vec<(Value, u32)> = Vec::new();
        for (input, value) in M::outs(last.after()) {
            if !stays(self.block, &self.kept, input, value) {
                moves.push((value, self.entry_local(input)));
            }
        }
        match self.closing {
            Closing::Kept => {}
            Closing::Value(value) => moves.push((value, self.entry_local(M::Input::FLAGS))),
            Closing::Lazy(lazy) => moves.extend([lazy.a, lazy.b].into_iter().zip(self.places.closing)),
        }
        for (value, _) in &moves {
            self.value(*value);
        }
        for (_, local) in moves.iter().rev() {
            self.op(Instruction::LocalSet(*local));
        }
        next_round(self, count);
    }
}
