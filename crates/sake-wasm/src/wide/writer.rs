//! 64 ビットのブロックの本体を書き出す道具 ([`super::module`] が順に呼ぶ)。

use sake_num::{Absent, OrAbsent as _};
use sake_ssa::ir::{Bin, Block, Step, Value};
use sake_ssa::isa::Statepoint;
use wasm_encoder::{BlockType, Instruction};

use super::places::Places;
use super::region::Shared;
use super::{Act, Target, abi, fast, cached_uses, Changes};
use crate::abi::Code;
use crate::body::Body;
use crate::divide::Stack;
use crate::emit::at;
use crate::plan::{DONE, pending_order};

mod state;
mod compute;
mod memory;

/// 関数の番号 (import の順)。
pub(super) const LOAD: u32 = 0;
pub(super) const STORE: u32 = 1;
pub(super) const COMPUTE: u32 = 2;
const CHAIN: u32 = 3;
pub(super) const RUN: u32 = 4;

/// 実行した命令の数。
#[derive(Clone, Copy)]
pub(super) enum Count {
    /// 書くときに決まっている数。
    Of(u32),
    /// 領域の [`DONE`] の局所変数が持つ数。
    Done,
}

impl Count {
    /// 数を i64 で積む命令。
    fn push(self) -> Instruction<'static> {
        match self {
            Count::Of(steps) => Instruction::I64Const(i64::from(steps)),
            Count::Done => Instruction::LocalGet(DONE),
        }
    }
}

/// ブロックの本体を書き出す途中の状態。
pub(super) struct Writer<'a, M: Target> {
    pub(super) block: &'a Block<M>,
    pub(super) changes: Option<&'a Changes<M>>,
    pub(super) places: Places,
    pub(super) code: Body,
    /// 本筋で計算した値。
    pub(super) done: Vec<bool>,
    /// 値ごとの、決まる時。
    pub(super) times: Vec<u32>,
    /// 本筋で計算する値の番号を、決まる時の順に並べたもの。
    pub(super) order: Vec<usize>,
    /// [`Writer::order`] のうち、次に見る位置。
    pub(super) next: usize,
    /// 抜け道で使い回す値の印と順番。
    pub(super) need: Vec<bool>,
    pub(super) pending: Vec<usize>,
    /// 使う所で式のまま書く値。
    pub(super) inline: Vec<bool>,
    /// 作用の番号ごとの、その値の番号。
    pub(super) loaded: Vec<Option<usize>>,
    /// 領域の中のブロックなら、その領域。抜け道は状態を局所変数へ移し、領域の出口が記憶へ書く。
    pub(super) region: Option<&'a Shared<M>>,
    pub(super) path: super::MemoryPath,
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

    fn depth(&self) -> u32 {
        self.code.depth()
    }
}

impl<M: Target> Writer<'_, M> {
    /// # 契約
    /// - 後: 命令 `instruction` を末尾へ足す
    pub(super) fn op(&mut self, instruction: Instruction<'static>) {
        self.code.push(instruction);
    }

    /// 値 `value` の局所変数 (入口の値は入口の局所変数)。割り当てに無い値の番号は、module の検査が拒む。
    ///
    /// # 契約
    /// - 後: 割り当ての局所変数
    #[flux_rs::spec(fn(&Self, Value) -> u32)]
    fn local(&self, value: Value) -> u32 {
        self.places.value(value).absent(Absent::NotFound, u32::MAX)
    }

    /// 入口の状態 `input` の局所変数。割り当てに無い番号は、module の検査が拒む。
    ///
    /// # 契約
    /// - 後: 割り当ての局所変数
    #[flux_rs::spec(fn(&Self, M::Input) -> u32)]
    pub(super) fn entry_local(&self, input: M::Input) -> u32 {
        self.places.entry(M::slot(input)).absent(Absent::NotFound, u32::MAX)
    }

    /// 本筋の値のうち、時 `time` までに決まるものを、決まる時の順に一度ずつ計算する。
    ///
    /// # 契約
    /// - 後: 時 `time` までに決まる本筋の値を計算する命令を足す
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn advance(&mut self, time: u32) {
        while let Some(at) = self.order.get(self.next).copied() {
            if self.times.get(at).is_none_or(|t| *t > time) {
                break;
            }
            self.next = self.next.saturating_add(1);
            self.compute(at);
            if let Some(slot) = self.done.get_mut(at) {
                *slot = true;
            }
        }
    }

    /// ブロックの全ての命令: 作用を順に行い、本筋の値を全て計算する。
    ///
    /// # 契約
    /// - 拒む: 作用の番号が外なら `None`
    /// - 後: 全ての作用と本筋の値の命令を足す
    /// - 失敗: 変えうる self — 途中まで足した命令。呼び出し側は本体を捨てる
    pub(super) fn steps(&mut self) -> Option<()> {
        let block = self.block;
        let mut before: Option<&Step<M>> = None;
        for (index, step) in (0u32..).zip(&block.steps) {
            for k in step.range() {
                self.advance(k);
                self.effect(usize::try_from(k).ok()?, before, index, step)?;
            }
            before = Some(step);
        }
        self.advance(u32::MAX);
        Some(())
    }

    /// 命令 `step` の作用 `k`。命令の前の状態は `before` (無ければブロックの入口)、その命令は `index` 番目。
    ///
    /// # 契約
    /// - 前: 作用が使う値は計算してある @caller
    /// - 拒む: 作用の番号が外なら `None`
    /// - 後: 作用を速い経路で、外れたら import で行う命令を足す。完了しなければ命令の前の状態で Interpret、命令のバイトを書き換えたら命令の後の状態で Next
    #[flux_rs::spec(fn(&mut Self, usize, Option<&Step<M>>, u32, &Step<M>) -> Option<()>)]
    fn effect(&mut self, k: usize, before: Option<&Step<M>>, index: u32, step: &Step<M>) -> Option<()> {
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

    /// 命令 `step` の後の状態 (`None` ならブロックの入口の状態) で、`steps` 個の命令を実行したとして、理由 `code` で抜ける。
    ///
    /// # 契約
    /// - 前: `step` が `None` なら `steps` は 0 @caller
    /// - 後: 領域の中なら状態を局所変数へ移して領域の出口へ移り、他は状態を記憶へ書いて返る命令を足す。本筋でまだ計算していない値はここで計算する
    #[flux_rs::spec(fn(&mut Self, Option<&Step<M>>, u32, Code) -> ())]
    pub(super) fn exit(&mut self, step: Option<&Step<M>>, steps: u32, code: Code) {
        if self.region.is_some() {
            self.region_leave(step, steps, code);
            return;
        }
        // 入口の状態なら、記憶の値がどれも (次の番地も) 正しい。
        if let Some(step) = step {
            self.store_state(step, steps);
            self.add_steps(Count::Of(steps));
        }
        self.op(Instruction::I32Const(code.number()));
        self.op(Instruction::Return);
    }

    /// ブロックの終わりまで実行した状態を記憶へ書き、残りの実行量で次の番地のブロックへ移る ([`crate::chain`])。
    ///
    /// # 契約
    /// - 前: `steps` は実行量を超えない @caller
    /// - 後: 最後の命令 `last` の後の状態と命令の数を記憶へ書き、`env.chain(残りの実行量, 次の番地)` を末尾呼び出しする命令を足す
    #[flux_rs::spec(fn(&mut Self, &Step<M>, u32) -> ())]
    pub(super) fn depart(&mut self, last: &Step<M>, steps: u32) {
        self.store_state(last, steps);
        self.add_steps(Count::Of(steps));
        self.chain(Count::Of(steps), |writer| writer.value(last.after().next()));
    }

    /// 実行した命令の数 (`count` が積む i64) を、記憶の数へ足す。
    ///
    /// # 契約
    /// - 後: 命令の数の欄へ足す命令を足す
    pub(super) fn add_steps(&mut self, count: Count) {
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I64Load(at(abi::STEPS, 3)));
        self.op(count.push());
        self.op(Instruction::I64Add);
        self.op(Instruction::I64Store(at(abi::STEPS, 3)));
    }

    /// 残りの実行量 (`count` が積む i64 を引いたもの) で、`next` が積む番地のブロックへ移る。
    ///
    /// # 契約
    /// - 前: 状態は記憶へ書いてある @caller
    /// - 後: `env.chain` を末尾呼び出しする命令を足す
    pub(super) fn chain<F: FnOnce(&mut Self)>(&mut self, count: Count, next: F) {
        self.op(Instruction::LocalGet(0));
        self.op(count.push());
        self.op(Instruction::I64Sub);
        next(self);
        self.op(Instruction::ReturnCall(CHAIN));
    }

    /// 命令 `step` の後の状態と次の番地に要る値のうち、本筋でまだ計算していないものを計算する。
    ///
    /// # 契約
    /// - 後: 要る値を計算する命令を足す
    pub(super) fn settle(&mut self, step: &Step<M>, completed: u32) {
        let mut need = core::mem::take(&mut self.need);
        let mut pending = core::mem::take(&mut self.pending);
        pending_order(self.block, cached_uses(self.block, step, self.changes, completed).into_iter().chain([step.after().next()]), &self.done, &mut need, &mut pending);
        for at in pending.iter().copied() {
            self.compute(at);
        }
        self.need = need;
        self.pending = pending;
    }
}
