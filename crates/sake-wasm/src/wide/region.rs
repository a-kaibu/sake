//! 領域: 分岐でつながるブロックを、一つの Wasm の関数にする (先頭へ戻る一つのブロックもこの形)。
//!
//! 一つのブロックの module は、終わりで状態を記憶へ書き、`env.chain` で次のブロックへ移り、次のブロックが読み直す。
//! 領域では、レジスタ (128 ビットのものも) とフラグを局所変数に置いたまま `br` で移る。関数の形は [`crate::ways`] にある。
//!
//! ブロックごとの約束は一つのブロックの module と同じ: 入口で命令の分の実行量を確かめ、無ければそのブロックの入口の状態で
//! [`Code::Short`] で返る。途中で抜けるときは、その命令の前か後の状態を局所変数へ移し、一つだけの出口が記憶へ書く。
//!
//! 走っている間、状態の記憶の [`abi::NEXT`] は領域の入口の番地のままである。ホストはそこから領域の全ての命令の範囲を引くので、
//! 領域のどのブロックの書き換えも見つかる。

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::{Block, Step, Value};
use sake_ssa::isa::{Entry, LazyFlags, Statepoint, Word};
use wasm_encoder::{BlockType, Instruction};

use super::places::{CODE, LAZY_OP, Room, STATUS, lazy, next};
use super::writer::Writer;
use super::{Sketch, Target, abi, changes};
use crate::abi::Code;
use crate::body::Body;
use crate::emit::at;
use crate::plan::{DONE, short_of};
use crate::ways::{self, Exit, Way, flags_through};

/// 領域の全てのブロックについて分かっていること。
#[derive(Clone, Debug)]
pub(super) struct Shared<M: Target> {
    /// どれかの命令の後で入口の値と違いうる欄 (フラグの他)。出口が局所変数から書く。
    changed: Vec<M::Input>,
    /// どれかの命令がフラグを書くか。書くなら、ブロックの境でフラグの欄に書くべき値を、入口のフラグと [`LAZY_OP`]・[`lazy`] の
    /// 局所変数が持つ。
    flags: bool,
}

impl<M: Target> Shared<M> {
    /// # 契約
    /// - 後: ブロック `blocks` のどれかの命令の後で変わる欄の全てと、フラグを書くか @test(joined_x64_programs_match_the_reference)
    fn of(blocks: &[Block<M>]) -> Shared<M> {
        let steps = || blocks.iter().flat_map(|block| block.steps.iter().map(move |step| (block, step)));
        let mut slots: Vec<bool> = (0..M::SLOTS).map(|_| false).collect();
        for (input, _) in steps().flat_map(|(block, step)| changes(block, step)) {
            if let Some(slot) = usize::try_from(M::slot(input)).ok().and_then(|at| slots.get_mut(at)) {
                *slot = true;
            }
        }
        let changed = M::Input::all().filter(|input| usize::try_from(M::slot(*input)).ok().and_then(|at| slots.get(at)) == Some(&true)).collect();
        Shared { changed, flags: steps().any(|(block, step)| flags_write(block, step) != FlagsWrite::Unchanged) }
    }
}

/// 先頭のアドレスの順に並んだブロック `blocks` を一つの関数にした module。`ways` はブロックごとの終わりの行き先。
///
/// # 契約
/// - 前: `blocks` の最初が入口で、先頭は昇順 @caller
/// - 拒む: module にできないブロックがあるか、ブロックが無ければ `None`
/// - 後: どのブロックから出ても、一つずつの module をつないだときと同じ状態・実行数・理由になる module @test(joined_x64_programs_match_the_reference) @test(joined_arm64_programs_match_the_reference) @test(an_x64_region_stops_at_every_budget)
pub(super) fn module<M: Target>(head: &super::head::Head, blocks: &[Block<M>], ways: &[Way<M::Word>]) -> Option<Vec<u8>> {
    // フラグの値は一つのまとまりとして読むので、要るビットは 0 か 1。
    let through = flags_through(blocks, ways, 1, |block, full| Sketch::new(block, |_| {}, full).map_or(1, |sketch| u32::from(sketch.reads(M::Input::FLAGS))));
    let shared = Shared::of(blocks);
    let sketches: Vec<Sketch<'_, M>> = blocks.iter().zip(ways).zip(&through).map(|((block, way), (_, full))| Sketch::new(block, |roots: &mut Vec<Value>| roots.extend(way.chooser()), *full)).collect::<Option<_>>()?;
    let reads_flags = through.first()?.0 != 0;
    let needs = |input: M::Input| if input == M::Input::FLAGS { shared.flags || reads_flags } else { shared.changed.contains(&input) || sketches.iter().any(|sketch| sketch.reads(input)) };
    let entries: Vec<M::Input> = M::Input::all().filter(|input| needs(*input)).collect();
    let room = sketches.iter().fold(Room::new::<M>(needs), |room, sketch| room.with(sketch.values));
    let memory = blocks.iter().any(|block| !block.effects.is_empty());
    let mut code = Body::with_capacity(blocks.iter().map(|block| block.nodes.len()).sum::<usize>().saturating_mul(16));
    for (index, ((sketch, way), (_, full))) in sketches.into_iter().zip(ways).zip(&through).enumerate() {
        let (block, count) = (sketch.block, sketch.count);
        let mut writer = sketch.draw(&room, code, Some(&shared))?;
        if index == 0 {
            writer.begin(memory, &entries);
            writer.region_entry(&shared, reads_flags);
            ways::open(&mut writer, blocks.len());
        } else {
            writer.op(Instruction::End);
        }
        // ブロックの全ての命令を実行するだけの実行量が無ければ、このブロックの入口の状態で出る。
        short_of(&mut writer, count);
        writer.op(Instruction::If(BlockType::Empty));
        writer.exit(None, 0, Code::Short);
        writer.op(Instruction::End);
        writer.steps()?;
        match *way {
            Way::To(_) => {}
            Way::Fork(value, _, _) => writer.truth(value),
            Way::Anywhere(value) => writer.value(value),
        }
        writer.carry(block.steps.last()?, *full);
        ways::count_steps(&mut writer, count);
        ways::go(&mut writer, blocks, index, *way, Exit { next: next::<M>(), status: STATUS });
        if index.checked_add(1) == Some(blocks.len()) {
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
    /// - 変える: self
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
    /// - 後: 変わる欄の入口の局所変数と、フラグを書く命令なら入口のフラグと遅延したフラグの局所変数を、命令の後の値にする命令を足す (全て読んでから書く) @test(joined_x64_programs_match_the_reference)
    /// - 変える: self
    fn carry(&mut self, step: &Step<M>, full: bool) {
        let block = self.block;
        // 値は別の欄の入口の局所変数のこともある (XCHG など) ので、全て積んでから逆の順に写す。
        let mut moves: Vec<(Value, u32)> = changes(block, step).map(|(input, value)| (value, self.entry_local(input))).collect();
        let flags = self.entry_local(M::Input::FLAGS);
        let op = match flags_write(block, step) {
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
        for (value, _) in &moves {
            self.value(*value);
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
    /// - 後: 状態と次の番地を局所変数へ移し、`steps` を数え、理由を置いて出口へ移る命令を足す @test(joined_x64_programs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Option<&Step<M>>, u32, Code) -> ())]
    pub(super) fn region_leave(&mut self, step: Option<&Step<M>>, steps: u32, code: Code) {
        match step {
            Some(step) => {
                self.settle(step);
                self.value(step.after().next());
                self.carry(step, false);
            }
            None => self.op(Instruction::I64Const(self.block.start().long().cast_signed())),
        }
        self.op(Instruction::LocalSet(next::<M>()));
        ways::count_steps(self, steps);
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
    /// - 後: 構造を閉じ、変わりうる欄・次の番地・フラグ・実行数を記憶へ書き、理由があればそれで返り、無ければ次のブロックへつなぐ命令を足す @test(joined_x64_programs_match_the_reference)
    /// - 変える: self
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
        let [a, b] = lazy::<M>();
        for (local, offset) in [(a, abi::LAZY_A), (b, abi::LAZY_B)].into_iter().filter(|_| shared.flags).chain([(next::<M>(), abi::NEXT)]) {
            self.op(Instruction::I32Const(0));
            self.op(Instruction::LocalGet(local));
            self.op(Instruction::I64Store(at(offset, 3)));
        }
        let count = Instruction::LocalGet(DONE);
        self.add_steps(&count);
        self.op(Instruction::LocalGet(CODE));
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::LocalGet(CODE));
        self.op(Instruction::Return);
        self.op(Instruction::End);
        self.chain(&count, |writer| writer.op(Instruction::LocalGet(next::<M>())));
        self.op(Instruction::End);
    }
}
