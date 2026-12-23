//! 領域: 分岐でつながるいくつものブロックを、一つの Wasm の関数にする。
//!
//! 一つのブロックの module は、終わりで状態を記憶へ書き、`env.chain` で次のブロックへ移り、次のブロックが読み直す。
//! 短いブロックの多い周では、この受け渡しが周の仕事より多い。領域では、レジスタと EFLAGS を局所変数に置いたまま
//! `br` で移る。
//!
//! ブロックは先頭のアドレスの順に並べ、入口 (一番低いアドレス) を `loop` の頭にする。前へ (高いアドレスへ) の分岐は
//! `block` の終わりへ、入口へ戻る分岐は `loop` の頭へ移る。それ以外の行き先は領域の外で、状態を書いて
//! `env.chain` で移る ([`crate::region`] がこの形になるブロックだけを集める)。
//!
//! ブロックごとの約束は一つのブロックの module と同じ: 入口で命令の分の実行量を確かめ、無ければそのブロックの入口の
//! 状態で [`Code::Short`] で返る。途中で抜けるときは、その命令の前か後の状態を書く。XMM・x87・MMX はブロックの終わりで
//! 記憶へ書き、次のブロックが読み直す。

use sake_cpu::ieee::Size;
use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::{Block, Step};
use wasm_encoder::{BlockType, Instruction};

use super::entry::{entry_reads, holds_entry, kept};
use super::layout::Room;
use super::sketch::{Drawn, Sketch, Style, entry_need};
use super::{DONE, ENTRY, ENTRY_FLAGS, REG_SLOTS, Tier, at_state, x87};
use crate::abi::{self, Code};
use crate::body::Body;
use crate::head::Head;
use crate::ways::{self, Way, flags_through};

/// 領域の全てのブロックが共に使う局所変数と、領域について分かっていること。
#[derive(Clone, Copy, Debug)]
pub(super) struct Shared {
    /// どのブロックも入口の値のまま残すレジスタ (番号の順)。記憶の値がいつも正しい。
    pub(super) kept: [bool; 8],
    /// どれかのブロックが EFLAGS を書くか。書くなら、ブロックの境で EFLAGS の欄 (FLAGS・LAZY_OP・LAZY_A・LAZY_B) に
    /// 書くべき値を ENTRY_FLAGS・lazy_op・lazy_a・lazy_b の局所変数が持つ。
    pub(super) flags: bool,
    /// 領域を出るときの次の EIP。
    next: u32,
    /// 領域を出る理由 ([`Code`] の番号。Next なら書かず 0 のまま)。
    code: u32,
    lazy_op: u32,
    lazy_a: u32,
    lazy_b: u32,
}

/// 領域だけが使う i32 の局所変数の数 (next・code・lazy_op・lazy_a・lazy_b)。
pub(super) const LOCALS: u32 = 5;

/// 先頭のアドレスの順に並んだブロック `blocks` (二つ以上) を一つの関数にした module。
///
/// # 契約
/// - 前: `blocks` の最初が入口で、先頭は昇順 @caller
/// - 拒む: module にできないブロックがあれば `None`
/// - 後: どのブロックから出ても、一つずつの module をつないだときと同じ状態・実行数・理由になる module @test(joined_programs_match_the_reference) @test(a_region_stops_at_every_budget) @test(a_region_that_rewrites_its_later_block_runs_the_new_code)
///
/// 篩型で絞らない: 整数を受け取らず返さない (module のバイト列を作るだけ)
#[flux_rs::spec(fn(&Head, &[Block], bool, Size) -> Option<Vec<u8>>)]
pub(super) fn module(head: &Head, blocks: &[Block], compact_exits: bool, native: Size) -> Option<Vec<u8>> {
    let form = x87::Form::of(head, native);
    let ways: Vec<Way<u32>> = blocks.iter().map(Way::of).collect::<Option<_>>()?;
    let through = flags_through(blocks, &ways, sake_cpu::Flags::STATUS, entry_need);
    let sketches: Vec<Sketch<'_>> = blocks
        .iter()
        .zip(&ways)
        .zip(&through)
        .map(|((block, way), (need, full))| Sketch::within(block, form, *need, *full, way.chooser()))
        .collect::<Option<_>>()?;
    let room = sketches.iter().map(Room::of).collect::<Option<Vec<_>>>()?.into_iter().reduce(Room::with)?;
    let first = room.extra();
    let at = |n: u32| first.saturating_add(n);
    let mut shared = Shared {
        kept: [true; 8],
        flags: sketches.iter().any(|sketch| flags_write(sketch.block, &sketch.last) != FlagsWrite::Unchanged),
        next: at(0),
        code: at(1),
        lazy_op: at(2),
        lazy_a: at(3),
        lazy_b: at(4),
    };
    for sketch in &sketches {
        for (slot, kept) in shared.kept.iter_mut().zip(kept(sketch.block)) {
            *slot = *slot && kept;
        }
    }
    let style = Style { compact_exits, shared_bases: true, region: Some(shared) };
    let need = through.first()?.0;
    let mut code = Body::with_capacity(blocks.iter().map(|block| block.nodes.len()).sum::<usize>().saturating_mul(16));
    let mut last = None;
    for (index, (sketch, way)) in sketches.into_iter().zip(&ways).enumerate() {
        let (count, full) = (sketch.count, sketch.full);
        let Drawn { mut tier, times, size } = sketch.draw(head, room, code, style);
        if index == 0 {
            let mut loaded = [false; 8];
            for block in blocks {
                for (slot, read) in loaded.iter_mut().zip(entry_reads(block, shared.kept)) {
                    *slot = *slot || read;
                }
            }
            tier.prologue(loaded);
            tier.materialize_entry(need);
            tier.region_entry(shared, size.floats, blocks.len());
        } else {
            tier.op(Instruction::End);
        }
        tier.part(shared, count, &times)?;
        tier.part_end(shared, blocks, index, *way, count, full);
        code = core::mem::take(&mut tier.code);
        if index.checked_add(1) == Some(blocks.len()) {
            tier.code = code;
            tier.region_exit(shared);
            last = Some(size.wrap(head, &tier.code));
            code = Body::default();
        }
    }
    last
}

impl Tier<'_> {
    /// 領域の入口: 表と領域の先頭、速い MXCSR、遅延したフラグの欄を局所変数へ読み、`loop` と、入口でないブロックごとの `block` を開く。
    ///
    /// # 契約
    /// - 後: 欄を読む命令と、領域の構造を開く命令 ([`ways::open`]) を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shared, bool, usize) -> ())]
    fn region_entry(&mut self, shared: Shared, floats: bool, blocks: usize) {
        crate::fast::load_bases(&mut self.code, self.bases);
        if floats {
            self.load_fast_mxcsr();
        }
        if shared.flags {
            for (offset, to) in [(abi::LAZY_OP, shared.lazy_op), (abi::LAZY_A, shared.lazy_a), (abi::LAZY_B, shared.lazy_b)] {
                self.konst(0);
                self.op(Instruction::I32Load(at_state(offset)));
                self.op(Instruction::LocalSet(to));
            }
        }
        ways::open(self, blocks);
    }

    /// ブロックの本体。
    ///
    /// # 契約
    /// - 拒む: 作用の番号が表の外なら `None`
    /// - 後: 実行量が `count` より少なければ入口の状態で Short で出て、他は全ての作用を行う命令を足す @test(a_region_stops_at_every_budget)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数と時刻はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shared, u32, &[u32]) -> Option<()>)]
    fn part(&mut self, shared: Shared, count: u32, times: &[u32]) -> Option<()> {
        // ブロックの全ての命令を実行するだけの実行量が無ければ、このブロックの入口の状態で出る。
        crate::plan::short_of(self, count);
        self.op(Instruction::If(BlockType::Empty));
        self.region_leave(shared, None, 0, Code::Short);
        self.op(Instruction::End);
        self.load_halves();
        self.x87_entry();
        self.mmx_entry();
        self.steps(times)
    }

    /// ブロックの終わり: 後の状態を局所変数へ移し、次のブロックへ移る。
    ///
    /// # 契約
    /// - 後: XMM・x87・MMX を記憶へ、レジスタと EFLAGS を局所変数へ書き、`count` を数え、行き先が領域の中ならそのブロックへ、外なら出口へ移る命令を足す @test(joined_programs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数と番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shared, &[Block], usize, Way<u32>, u32, bool) -> ())]
    fn part_end(&mut self, shared: Shared, blocks: &[Block], index: usize, way: Way<u32>, count: u32, full: bool) {
        let block = self.block;
        let Some(last) = block.steps.last().copied() else { return };
        self.flush_halves();
        self.x87_flush(Some(last));
        self.mmx_flush(Some(last));
        if let Some(value) = way.chooser() {
            self.value(value);
        }
        self.carry(shared, last, full);
        ways::count_steps(self, count);
        ways::go(self, blocks, index, way, ways::Exit { next: shared.next, status: self.status });
    }

    /// 命令 `step` の後のレジスタと EFLAGS を、ブロックの境の局所変数へ移す。`full` なら EFLAGS は値そのものにする。
    ///
    /// # 契約
    /// - 前: 状態を書くのに要る値は計算してある @caller
    /// - 後: 変わるレジスタの入口の局所変数と、EFLAGS を書く命令なら ENTRY_FLAGS と遅延したフラグの局所変数を、命令の後の値にする命令を足す (全て読んでから書く) @test(joined_programs_match_the_reference)
    /// - 変える: self
    fn carry(&mut self, shared: Shared, step: Step, full: bool) {
        let block = self.block;
        let state = step.after();
        // 値は別の欄の入口の局所変数のこともある (XCHG など) ので、全て積んでから逆の順に写す。
        let mut targets: Vec<u32> = Vec::new();
        for ((index, _), value) in REG_SLOTS.into_iter().zip(state.regs) {
            if !holds_entry(block, index, value) {
                self.value(value);
                targets.push(ENTRY.saturating_add(index));
            }
        }
        let mut op = None;
        match flags_write(block, &step) {
            FlagsWrite::Unchanged => {}
            FlagsWrite::Lazy(lazy) if !full => {
                for (value, target) in [(lazy.a, shared.lazy_a), (lazy.b, shared.lazy_b)].into_iter().chain(writes_prior(block, lazy).then_some((lazy.prior, ENTRY_FLAGS))) {
                    self.value(value);
                    targets.push(target);
                }
                op = Some(lazy.op.code());
            }
            FlagsWrite::Lazy(_) | FlagsWrite::Value(_) => {
                self.value(state.flags);
                targets.push(ENTRY_FLAGS);
                op = Some(0);
            }
        }
        for target in targets.iter().rev() {
            self.op(Instruction::LocalSet(*target));
        }
        if let Some(op) = op {
            self.konst(op);
            self.op(Instruction::LocalSet(shared.lazy_op));
        }
    }

    /// 命令 `step` の後 (`None` ならこのブロックの入口) の状態で、理由 `code` で領域を出る。状態は局所変数へ移すだけで、
    /// 記憶へは一つだけの出口 ([`Tier::region_exit`]) が書く (抜け道ごとに書くと module が倍の大きさになる)。
    ///
    /// # 契約
    /// - 前: XMM・x87・MMX は記憶へ書いてある @caller
    /// - 後: 状態と次の EIP を局所変数へ移し、`steps` を数え、理由を置いて出口へ移る命令を足す @test(joined_programs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shared, Option<Step>, u32, Code) -> ())]
    pub(super) fn region_leave(&mut self, shared: Shared, step: Option<Step>, steps: u32, code: Code) {
        match step {
            Some(step) => {
                self.settle_state(step);
                self.value(step.after().eip);
                self.carry(shared, step, false);
            }
            None => self.konst(self.block.start()),
        }
        self.op(Instruction::LocalSet(shared.next));
        ways::count_steps(self, steps);
        if code != Code::Next {
            self.op(Instruction::I32Const(code.number()));
            self.op(Instruction::LocalSet(shared.code));
        }
        ways::out(self);
    }

    /// 領域の外へ出る所: 局所変数の状態を記憶へ書き、次のブロックへ移るか、実行量が足りないと報せる。
    ///
    /// # 契約
    /// - 前: 開いているのは `loop` と外の `block` だけ @caller
    /// - 後: 構造を閉じ、レジスタ・EIP・EFLAGS・実行数を記憶へ書き、理由があればそれで返り、無ければ次のブロックへつなぐ命令を足す @test(joined_programs_match_the_reference)
    /// - 変える: self
    fn region_exit(&mut self, shared: Shared) {
        self.op(Instruction::End);
        self.op(Instruction::End);
        self.store_entry_registers();
        self.konst(0);
        self.op(Instruction::LocalGet(shared.next));
        self.op(Instruction::I32Store(at_state(abi::EIP)));
        self.store_carried_flags(shared);
        let used = [Instruction::LocalGet(DONE)];
        crate::emit::add_steps(&mut self.code, crate::emit::Counter::Optimized, &used);
        self.op(Instruction::LocalGet(shared.code));
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::LocalGet(shared.code));
        self.op(Instruction::Return);
        self.op(Instruction::End);
        crate::emit::chain(&mut self.code, shared.next, &used, self.chain);
        self.op(Instruction::End);
    }

    /// ブロックの境の EFLAGS の欄を記憶へ書く。
    ///
    /// # 契約
    /// - 後: 領域のブロックが EFLAGS を書くなら、FLAGS・LAZY_OP・LAZY_A・LAZY_B の欄を局所変数から書く命令を足す @test(joined_programs_match_the_reference)
    /// - 変える: self.code
    fn store_carried_flags(&mut self, shared: Shared) {
        if !shared.flags {
            return;
        }
        for (offset, from) in [(abi::FLAGS, ENTRY_FLAGS), (abi::LAZY_OP, shared.lazy_op), (abi::LAZY_A, shared.lazy_a), (abi::LAZY_B, shared.lazy_b)] {
            self.konst(0);
            self.op(Instruction::LocalGet(from));
            self.op(Instruction::I32Store(at_state(offset)));
        }
    }
}
