//! 領域: 入口を回るループのブロックを、一つの Wasm の関数にする (先頭へ戻る一つのブロックもこの形)。
//!
//! 一つのブロックの module は、終わりで状態を記憶へ書き、`env.chain` で次のブロックへ移り、次のブロックが読み直す。
//! 領域では、レジスタ (128 ビットのものも) とフラグを局所変数に置いたまま `br` で移る。関数の形は [`crate::ways`] にある。
//!
//! ブロックごとの約束は一つのブロックの module と同じ: 入口で命令の分の実行量を確かめ、無ければそのブロックの入口の状態で
//! [`Code::Short`] で返る。途中で抜けるときは、その命令の前か後の状態を局所変数へ移し、一つだけの出口が記憶へ書く。
//!
//! 入口でない自分へ分岐するブロック (内側の繰り返し) は、そのブロックだけの `loop` で回る。
//!
//! 呼び出しを含むループは、復帰の番地が呼び出しの次と同じときだけ、復帰から継続先のブロックへ領域の中で移る
//! ([`crate::region::Continuation`])。継続先の行き先が入口と領域の外だけなら末尾へ書いて前への `br` で移り、他は印を立てて
//! `loop` の頭から移る。
//!
//! 走っている間、状態の記憶の [`abi::NEXT`] は領域の入口の番地のままである。ホストはそこから領域の全ての命令の範囲を引くので、
//! 領域のどのブロックの書き換えも見つかる。

use sake_isa::Addr64;
use sake_ordered::BTreeSet;

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::{Block, Step, Value};
use sake_ssa::isa::{Entry, LazyFlags, Statepoint, Word};
use wasm_encoder::{BlockType, Instruction};

use super::places::{CODE, LAZY_OP, RESUME, Room, STATUS, lazy, next};
use super::writer::{Count, Writer};
use super::{Sketch, Target, abi, changes};
use crate::abi::Code;
use crate::body::Body;
use crate::divide::Stack;
use crate::emit::at;
use crate::plan::{count_steps, short_of};
use self::guards::{guarded, stays};
use crate::region::Continuation;
use crate::ways::{self, Branches, Exit, Order, Resume, Way, flags_through, inside};

/// 領域の全てのブロックについて分かっていること。
#[derive(Debug)]
pub(super) struct Shared<M: Target> {
    /// どれかの命令の後で入口の値と違いうる欄 (フラグの他)。出口が局所変数から書く。
    changed: Vec<M::Input>,
    /// どれかの命令がフラグを書くか。書くなら、ブロックの境でフラグの欄に書くべき値を、入口のフラグと [`LAZY_OP`]・[`lazy`] の
    /// 局所変数が持つ。
    flags: bool,
}

impl<M: Target> Shared<M> {
    /// # 契約
    /// - 後: ブロック `blocks` のどれかの命令の後で変わる欄の全てと、フラグを書くか @test(x64_runs_match_the_reference_at_every_budget)
    fn of(blocks: &[Block<M>]) -> Shared<M> {
        let slots = changed_slots(blocks);
        let changed = M::Input::all().filter(|input| slots.contains(&M::slot(*input))).collect();
        let flags = blocks.iter().any(|block| block.steps.iter().any(|step| flags_write(block, step) != FlagsWrite::Unchanged));
        Shared { changed, flags }
    }
}

/// 命令の状態を一度ずつ調べ、変わる欄の番号を集める。
fn changed_slots<M: Target>(blocks: &[Block<M>]) -> BTreeSet<u32> {
    blocks.iter().flat_map(|block| block.steps.iter().flat_map(move |step| changes(block, step).into_iter().map(|(input, _)| M::slot(input)))).collect()
}

/// 入口から始まるブロック `blocks` を一つの関数にした module。`ways` はブロックごとの終わりの行き先。
///
/// # 契約
/// - 前: `blocks` の最初が入口 @caller
/// - 拒む: module にできないブロックがあるか、ブロックが無ければ `None`
/// - 後: どのブロックから出ても、一つずつの module をつないだときと同じ状態・実行数・理由になる module @test(x64_runs_match_the_reference_at_every_budget) @test(arm64_runs_match_the_reference_at_every_budget) @test(an_x64_region_stops_at_every_budget)
pub(super) fn module<M: Target>(head: &super::head::Head, blocks: &[Block<M>], ways: &[Way<M::Word>], continuation: Option<&Continuation<Addr64>>, guards: &[(Addr64, Addr64)], path: super::MemoryPath) -> Option<Vec<u8>> {
    module_with_need(head, blocks, ways, continuation, guards, path, flags::need)
}

fn module_with_need<M: Target, N: Fn(&Block<M>, bool) -> u32>(head: &super::head::Head, blocks: &[Block<M>], ways: &[Way<M::Word>], continuation: Option<&Continuation<Addr64>>, guards: &[(Addr64, Addr64)], path: super::MemoryPath, need: N) -> Option<Vec<u8>> {
    // 継続先のブロックの番号。
    let resume_at = continuation.and_then(|plan| blocks.iter().position(|block| block.start().long() == plan.target.get())).filter(|at| *at != 0);
    let returns = |block: &Block<M>| continuation.is_some_and(|plan| plan.returns.iter().any(|start| start.get() == block.start().long()));
    // フラグの値は一つのまとまりとして読むので、要るビットは 0 か 1。
    let through = flags_through(blocks, ways, 1, need, |block| resume_at.filter(|_| returns(block)).into_iter().chain(guarded(blocks, guards, block).into_iter().map(|(_, at)| at)).collect::<Vec<_>>());
    let shared = Shared::of(blocks);
    let mut sketches: Vec<Sketch<'_, M>> = blocks.iter().zip(ways).zip(&through).map(|((block, way), through)| Sketch::new(block, way.chooser(), through.full, None)).collect::<Option<_>>()?;
    let reads_flags = through.first()?.need != 0;
    let needs = |input: M::Input| if input == M::Input::FLAGS { shared.flags || reads_flags } else { shared.changed.contains(&input) || sketches.iter().any(|sketch| sketch.reads(input)) };
    let entries: Vec<M::Input> = M::Input::all().filter(|input| needs(*input)).collect();
    let room = sketches.iter().fold(Room::new::<M>(needs), |room, sketch| room.with(sketch.values));
    let memory = blocks.iter().any(|block| !block.effects.is_empty());
    let mut code = Body::with_capacity(blocks.iter().map(|block| block.nodes.len()).sum::<usize>().saturating_mul(16));
    // 継続先から、入口の他の領域の中のブロックへの分岐が無ければ、末尾へ書いても全ての分岐を前への `br` で書ける。
    let order = Order {
        tail: resume_at.filter(|at| stays(blocks, guards, *at)).filter(|at| ways.get(*at).is_some_and(|way| way.targets().all(|target| inside(blocks, *at, target).is_none_or(|to| to == 0)))),
    };
    if let Some(tail) = order.tail {
        if tail >= sketches.len() {
            return None;
        }
        let sketch = sketches.remove(tail);
        sketches.push(sketch);
    }
    let resume = match resume_at {
        Some(at) => Some(Resume { target: blocks.get(at)?.start(), label: ways::level(blocks.len(), at, order), local: order.tail.is_none().then_some(RESUME) }),
        None => None,
    };
    for (emitted, sketch) in sketches.into_iter().enumerate() {
        let index = order.original(emitted, blocks.len());
        let (way, through) = (ways.get(index)?, through.get(index)?);
        let (block, count) = (sketch.block, sketch.count);
        let mut writer = sketch.draw(&room, code, Some(&shared), path)?;
        if emitted == 0 {
            writer.begin(memory, &entries);
            writer.region_entry(&shared, reads_flags);
            ways::open(&mut writer, blocks.len());
            if let Some(Resume { local: Some(local), label, .. }) = resume {
                writer.op(Instruction::LocalGet(local));
                writer.op(Instruction::I32Const(0));
                writer.op(Instruction::LocalSet(local));
                let to = ways::label(&writer, label);
                writer.op(Instruction::BrIf(to));
            }
        } else {
            writer.op(Instruction::End);
        }
        // 自分へ分岐するブロックは、自分だけの `loop` で回る (入口は領域の `loop` で回る)。
        let again = (index != 0 && way.targets().any(|target| target == block.start())).then(|| {
            writer.op(Instruction::Loop(BlockType::Empty));
            writer.depth()
        });
        // ブロックの全ての命令を実行するだけの実行量が無ければ、このブロックの入口の状態で出る。
        short_of(&mut writer, count, true);
        writer.op(Instruction::If(BlockType::Empty));
        writer.exit(None, 0, Code::Short);
        writer.op(Instruction::End);
        writer.steps()?;
        let mut branches = Branches::of(blocks, index, *way, order);
        if let Some(depth) = again {
            branches = branches.again(*way, block.start(), depth);
        }
        match *way {
            Way::To(_) => {}
            Way::Fork(value, _, _) => writer.truth(value),
            Way::Anywhere(value) => writer.value(value),
        }
        writer.carry(block.steps.last()?, through.full);
        count_steps(&mut writer, count);
        if matches!(way, Way::Anywhere(_)) {
            guards::compare(&mut writer, &guarded(blocks, guards, block), blocks.len(), order);
        }
        ways::go(&mut writer, *way, branches, Exit { next: next::<M>(), status: STATUS, inverted: false, resume: resume.filter(|_| returns(block)) });
        if again.is_some() {
            writer.op(Instruction::End);
        }
        if emitted.checked_add(1) == Some(blocks.len()) {
            writer.region_exit(&shared);
        }
        code = writer.code;
    }
    room.wrap::<M>(head, &code)
}

impl<M: Target> Writer<'_, M> {
    /// 領域の入口: フラグの遅延した形を局所変数へ読む。`reads_flags` なら値そのものを作る。
    ///
    /// # 契約
    /// - 前: 入口の状態は局所変数へ読んである @caller
    /// - 後: `reads_flags` なら入口のフラグの局所変数が今の値になり、他はブロックがフラグを書くなら遅延した形の局所変数が記憶と同じになる命令を足す
    fn region_entry(&mut self, shared: &Shared<M>, reads_flags: bool) {
        if reads_flags {
            self.materialize_flags();
        } else if shared.flags {
            self.op(Instruction::I32Const(0));
            self.op(Instruction::I32Load(at(abi::LAZY_OP, 2)));
            self.op(Instruction::LocalSet(LAZY_OP));
            for (local, offset) in lazy::<M>().into_iter().zip([abi::LAZY_A, abi::LAZY_B]) {
                self.op(Instruction::I32Const(0));
                self.op(Instruction::I64Load(at(offset, 3)));
                self.op(Instruction::LocalSet(local));
            }
        }
    }

    /// 命令 `step` の後の状態を、ブロックの境の局所変数へ移す。`full` ならフラグは値そのものにする。
    ///
    /// # 契約
    /// - 前: 状態を書くのに要る値は計算してある @caller
    /// - 後: 変わる欄の入口の局所変数と、フラグを書く命令なら入口のフラグと遅延したフラグの局所変数を、命令の後の値にする命令を足す (全て読んでから書く) @test(x64_runs_match_the_reference_at_every_budget)
    fn carry(&mut self, step: &Step<M>, full: bool) {
        let block = self.block;
        // 値は別の欄の入口の局所変数のこともある (XCHG など) ので、全て積んでから逆の順に写す。
        let mut moves: Vec<(Value, u32)> = changes(block, step).into_iter().map(|(input, value)| (value, self.entry_local(input))).collect();
        let flags = self.entry_local(M::Input::FLAGS);
        let write = flags_write(block, step);
        let op = match write {
            FlagsWrite::Unchanged => None,
            FlagsWrite::Lazy(form) if !full => {
                moves.extend([form.a, form.b].into_iter().zip(lazy::<M>()));
                if writes_prior(block, form) {
                    moves.push((form.prior, flags));
                }
                Some(form.op.code())
            }
            FlagsWrite::Lazy(_) | FlagsWrite::Value(_) => {
                moves.push((step.after().flags(), flags));
                Some(0)
            }
        };
        // full で遅延した形のとき、欄の値は形を env.compute で作ったもの (形の値は statepoint の値でないので、積む順の位置だけ合わせる)。
        let reconstruct = match write {
            FlagsWrite::Lazy(form) if full => Some(form),
            FlagsWrite::Lazy(_) | FlagsWrite::Unchanged | FlagsWrite::Value(_) => None,
        };
        for (at, (value, _)) in moves.iter().enumerate() {
            match reconstruct.filter(|_| at == moves.len().saturating_sub(1)) {
                Some(form) => {
                    self.op(Instruction::I32Const(form.op.code().saturating_add(super::far::FLAGS).cast_signed()));
                    self.value(form.a);
                    self.value(form.b);
                    self.value(form.prior);
                    self.op(Instruction::Call(super::writer::COMPUTE));
                }
                None => self.value(*value),
            }
        }
        for (_, local) in moves.iter().rev() {
            self.op(Instruction::LocalSet(*local));
        }
        if let Some(op) = op {
            self.op(Instruction::I32Const(op.cast_signed()));
            self.op(Instruction::LocalSet(LAZY_OP));
        }
    }

    /// 命令 `step` の後 (`None` ならこのブロックの入口) の状態で、理由 `code` で領域を出る。状態は局所変数へ移すだけで、
    /// 記憶へは一つだけの出口 ([`Writer::region_exit`]) が書く。
    ///
    /// # 契約
    /// - 後: 状態と次の番地を局所変数へ移し、`steps` を数え、理由を置いて出口へ移る命令を足す @test(x64_runs_match_the_reference_at_every_budget)
    #[flux_rs::spec(fn(&mut Self, Option<&Step<M>>, u32, Code) -> ())]
    pub(super) fn region_leave(&mut self, step: Option<&Step<M>>, steps: u32, code: Code) {
        match step {
            Some(step) => {
                self.settle(step, steps);
                self.value(step.after().next());
                self.carry(step, false);
            }
            None => self.op(Instruction::I64Const(self.block.start().long().cast_signed())),
        }
        self.op(Instruction::LocalSet(next::<M>()));
        count_steps(self, steps);
        if code != Code::Next {
            self.op(Instruction::I32Const(code.number()));
            self.op(Instruction::LocalSet(CODE));
        }
        ways::out(self);
    }

    /// 領域の外へ出る所: 局所変数の状態を記憶へ書き、理由があればそれで返り、無ければ次のブロックへ移る。
    ///
    /// # 契約
    /// - 前: 開いているのは `loop` と外の `block` だけ @caller
    /// - 後: 構造を閉じ、変わりうる欄・次の番地・フラグ・実行数を記憶へ書き、理由があればそれで返り、無ければ次のブロックへつなぐ命令を足す @test(x64_runs_match_the_reference_at_every_budget)
    fn region_exit(&mut self, shared: &Shared<M>) {
        self.op(Instruction::End);
        self.op(Instruction::End);
        for input in &shared.changed {
            self.store_entry_local(*input);
        }
        if shared.flags {
            self.store_entry_local(M::Input::FLAGS);
            self.op(Instruction::I32Const(0));
            self.op(Instruction::LocalGet(LAZY_OP));
            self.op(Instruction::I32Store(at(abi::LAZY_OP, 2)));
        }
        if shared.flags {
            let [a, b] = lazy::<M>();
            self.write_local(a, abi::LAZY_A);
            self.write_local(b, abi::LAZY_B);
        }
        self.write_local(next::<M>(), abi::NEXT);
        self.add_steps(Count::Done);
        self.op(Instruction::LocalGet(CODE));
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::LocalGet(CODE));
        self.op(Instruction::Return);
        self.op(Instruction::End);
        self.chain(Count::Done, |writer| writer.op(Instruction::LocalGet(next::<M>())));
        self.op(Instruction::End);
    }

    /// 局所変数 `local` を状態の記憶の `offset` へ書く。
    fn write_local(&mut self, local: u32, offset: u32) {
        self.op(Instruction::I32Const(0));
        self.op(Instruction::LocalGet(local));
        self.op(Instruction::I64Store(at(offset, 3)));
    }
}

mod flags;
mod guards;

#[cfg(test)]
mod tests;
