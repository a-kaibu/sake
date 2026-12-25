//! 領域: 分岐でつながるいくつものブロックを、一つの Wasm の関数にする。
//!
//! 一つのブロックの module は、終わりで状態を記憶へ書き、`env.chain` で次のブロックへ移り、次のブロックが読み直す。
//! 短いブロックの多い周では、この受け渡しが周の仕事より多い。領域では、レジスタと EFLAGS を局所変数に置いたまま
//! `br` で移る。
//!
//! ブロックは先頭のアドレスの順に並べ、入口 (一番低いアドレス) を `loop` の頭にする。前へ (高いアドレスへ) の分岐は
//! `block` の終わりへ、入口へ戻る分岐は `loop` の頭へ移る。それ以外の行き先は領域の外で、状態を書いて
//! `env.chain` で移る ([`crate::region`] がこの形になるブロックだけを集める)。
//! 値を確かめる復帰先は、既存の辺を変えずに末尾へ置ける場合だけ末尾へ置いて直接分岐する。
//!
//! ブロックごとの約束は一つのブロックの module と同じ: 入口で命令の分の実行量を確かめ、無ければそのブロックの入口の
//! 状態で [`Code::Short`] で返る。途中で抜けるときは、その命令の前か後の状態を書く。XMM・x87・MMX はブロックの終わりで
//! 記憶へ書き、次のブロックが読み直す。

use sake_cpu::ieee::Size;
use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::{Bin, Block, Node, Step, Value, Wide};
use wasm_encoder::{BlockType, Instruction};

use super::entry::{Untouched, entry_reads, holds_entry};
use super::layout::Room;
use super::sketch::{Drawn, Sketch, Style, entry_need};
use super::{DONE, ENTRY, ENTRY_FLAGS, REG_SLOTS, Tier, at_state, x87};
use crate::abi::{self, Code};
use crate::body::Body;
use crate::head::Head;

/// 領域の全てのブロックが共に使う局所変数と、領域について分かっていること。
#[derive(Clone, Copy, Debug)]
pub(super) struct Shared {
    /// どのブロックのどの命令の後も入口の値のまま残るレジスタと EFLAGS。どこから出ても記憶の値が正しいので、出口で書かない。
    /// EFLAGS が残らないなら、ブロックの境で EFLAGS の欄 (FLAGS・LAZY_OP・LAZY_A・LAZY_B) に書くべき値を
    /// ENTRY_FLAGS・lazy_op・lazy_a・lazy_b の局所変数が持つ。
    pub(super) untouched: Untouched,
    /// 領域を出るときの次の EIP。
    next: u32,
    /// 領域を出る理由 ([`Code`] の番号。Next なら書かず 0 のまま)。
    code: u32,
    lazy_op: u32,
    lazy_a: u32,
    lazy_b: u32,
    resume: Option<Resume>,
}

/// 確かめた継続先、その前方 label と、末尾に置けない場合だけ使う再開の局所変数。
#[derive(Clone, Copy, Debug)]
struct Resume {
    target: u32,
    label: u32,
    local: Option<u32>,
}

impl Shared {
    /// 末尾へ直接移れない継続先のある領域だけ、再開用の局所変数を一つ足す。
    pub(super) const fn locals(self) -> u32 {
        if matches!(self.resume, Some(Resume { local: Some(_), .. })) { LOCALS.saturating_add(1) } else { LOCALS }
    }
}

/// 領域だけが使う i32 の局所変数の数 (next・code・lazy_op・lazy_a・lazy_b)。
pub(super) const LOCALS: u32 = 5;

/// ブロックの終わりの行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// いつも同じアドレス。
    To(u32),
    /// 値が 0 でなければ一つ目、0 なら二つ目。
    Fork(Value, u32, u32),
    /// 値の指すアドレス。
    Anywhere(Value),
}

/// 領域の一部分の終端で必要な、行き先・実行数・フラグ・継続先の見通し。
#[derive(Clone, Copy)]
struct Finish {
    way: Way,
    count: u32,
    full: bool,
    guarded: bool,
    order: Order,
}

impl Way {
    /// 最後の命令の後の行き先。
    ///
    /// # 契約
    /// - 拒む: 命令が無ければ `None`
    /// - 後: 最後の statepoint の EIP が定数なら To、定数どうしの選択なら Fork、他は Anywhere @test(joined_programs_match_the_reference)
    pub(crate) fn of(block: &Block) -> Option<Way> {
        let eip = block.steps.last()?.after().eip;
        Some(match block.node(eip) {
            Some(Node::Const(k)) => Way::To(k),
            Some(Node::Select(c, a, b)) => match (block.constant(a), block.constant(b)) {
                (Some(a), Some(b)) => Way::Fork(c, a, b),
                (None, _) | (_, None) => Way::Anywhere(eip),
            },
            Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Wide(..) | Node::Packed(_)) | None => Way::Anywhere(eip),
        })
    }

    /// 分かっている行き先。
    pub(crate) fn targets(self) -> impl Iterator<Item = u32> {
        let both = match self {
            Way::To(a) => [Some(a), None],
            Way::Fork(_, a, b) => [Some(a), Some(b)],
            Way::Anywhere(_) => [None; 2],
        };
        both.into_iter().flatten()
    }
}

/// 継続先を末尾に移す場合の、番地順と書く順の対応。他のブロックの相対順は変えない。
#[derive(Clone, Copy)]
struct Order {
    tail: Option<usize>,
}

impl Order {
    const fn emitted(self, at: usize, count: usize) -> usize {
        match self.tail {
            Some(tail) if at == tail => count.saturating_sub(1),
            Some(tail) if at > tail => at.saturating_sub(1),
            _ => at,
        }
    }

    const fn original(self, at: usize, count: usize) -> usize {
        match self.tail {
            Some(tail) if at == count.saturating_sub(1) => tail,
            Some(tail) if at >= tail => at.saturating_add(1),
            _ => at,
        }
    }
}

/// `from` 番目のブロックから、先頭が `target` のブロックへ領域の中で移れるなら、その番号。
fn inside(blocks: &[Block], from: usize, target: u32) -> Option<usize> {
    let at = blocks.binary_search_by_key(&target, sake_ssa::ir::Block::start).ok()?;
    (at == 0 || at > from).then_some(at)
}

/// (x == 0) の否定は x 自体の非零判定。比較の結果 (0 または 1) と 1 の XOR の否定は元の比較。
/// 任意の整数の XOR は反転とみなさない。
fn inverse_operand(block: &Block, value: Value) -> Option<Value> {
    match block.node(value)? {
        Node::Bin(Bin::Eq, a, b) => crate::plan::equal_zero(block, a, b),
        Node::Bin(Bin::Xor, a, b) => {
            let (other, one) = if block.node(a) == Some(Node::Const(1)) { (b, a) } else { (a, b) };
            if block.node(one) == Some(Node::Const(1))
                && matches!(block.node(other), Some(Node::Bin(Bin::Eq | Bin::Ult | Bin::Slt, ..) | Node::Wide(Wide::OverU | Wide::OverS, ..)))
            {
                Some(other)
            } else {
                None
            }
        }
        Node::Const(_) | Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_) => None,
    }
}

/// ブロックごとの、入口の EFLAGS の要るビットと、最後の EFLAGS の値を次のブロックが読むか。
/// 値を確かめて移る継続先も、要るビットの伝播では行き先として扱う。
///
/// # 契約
/// - 後: 領域の中のどの道でも、要るビットを入口の局所変数が持つ組: EFLAGS を書かないブロックは次のブロックの要るビットも要り、書くブロックは次が状態フラグを読むなら値そのものを作る @test(joined_programs_match_the_reference)
///
/// 篩型で絞らない: ビットの集まりはどの値でも (増えるだけなので止まる)
fn flags_through(blocks: &[Block], ways: &[Way], continuation: Option<&crate::region::Continuation>) -> Vec<(u32, bool)> {
    let status = sake_cpu::Flags::STATUS;
    let mut through: Vec<(u32, bool)> = blocks.iter().map(|block| (entry_need(block, false), false)).collect();
    loop {
        let mut changed = false;
        for (from, (block, way)) in blocks.iter().zip(ways).enumerate().rev() {
            let guarded = continuation.filter(|plan| plan.returns.contains(&block.start())).and_then(|plan| blocks.binary_search_by_key(&plan.target, Block::start).ok());
            let after = way.targets().filter_map(|target| inside(blocks, from, target)).chain(guarded).filter_map(|at| through.get(at)).fold(0, |bits, (need, _)| bits | need & status);
            let Some(slot) = through.get_mut(from) else { continue };
            let unchanged = block.steps.last().is_none_or(|last| flags_write(block, last) == FlagsWrite::Unchanged);
            let next = if unchanged {
                (slot.0 | after, false)
            } else if after != 0 && !slot.1 {
                (entry_need(block, true), true)
            } else {
                *slot
            };
            changed |= next != *slot;
            *slot = next;
        }
        if !changed {
            return through;
        }
    }
}

/// 先頭のアドレスの順に並んだブロック `blocks` (二つ以上) を一つの関数にした module。
///
/// # 契約
/// - 前: `blocks` の最初が入口で、先頭は昇順 @caller
/// - 拒む: module にできないブロックがあれば `None`
/// - 後: どのブロックから出ても、一つずつの module をつないだときと同じ状態・実行数・理由になる module @test(joined_programs_match_the_reference) @test(a_region_stops_at_every_budget) @test(a_region_that_rewrites_its_later_block_runs_the_new_code)
///
/// 篩型で絞らない: 整数を受け取らず返さない (module のバイト列を作るだけ)
pub(super) fn module(head: &Head, blocks: &[Block], continuation: Option<&crate::region::Continuation>, compact_exits: bool, native: Size) -> Option<Vec<u8>> {
    let form = x87::Form::of(head, native);
    let ways: Vec<Way> = blocks.iter().map(Way::of).collect::<Option<_>>()?;
    let through = flags_through(blocks, &ways, continuation);
    // 成功すればブロックごとに一つの見通しを使う。Option の collect で大きな Sketch の列を何度も伸ばさない。
    let mut sketches = Vec::with_capacity(blocks.len());
    for ((block, way), (need, full)) in blocks.iter().zip(&ways).zip(&through) {
        let leaves = match *way {
            Way::To(_) => None,
            Way::Fork(value, _, _) | Way::Anywhere(value) => Some(value),
        };
        sketches.push(Sketch::within(block, form, *need, *full, leaves)?);
    }
    // 見通しの全てを作った後、必要な広さの最大だけを持つ。
    let mut rooms = sketches.iter().map(Room::of);
    let first_room = rooms.next()??;
    let room = rooms.try_fold(first_room, |room, other| Some(room.with(other?)))?;
    let first = room.extra();
    let at = |n: u32| first.saturating_add(n);
    let resume_at = continuation.and_then(|plan| blocks.binary_search_by_key(&plan.target, Block::start).ok()).filter(|at| *at != 0);
    // 継続先から既存領域の入口以外への内向きの辺が無ければ、末尾へ移しても全ての既存の辺を維持できる。
    let order = Order { tail: resume_at.filter(|at| ways.get(*at).is_some_and(|way| {
        way.targets().all(|target| inside(blocks, *at, target).is_none_or(|to| to == 0))
    })) };
    if let Some(tail) = order.tail {
        if tail >= sketches.len() { return None; }
        let sketch = sketches.remove(tail);
        sketches.push(sketch);
    }
    let resume = continuation.zip(resume_at).and_then(|(plan, at)| {
        let emitted = order.emitted(at, blocks.len());
        let label = TOP.saturating_add(u32::try_from(blocks.len().saturating_sub(emitted)).ok()?);
        Some(Resume { target: plan.target, label, local: order.tail.is_none().then_some(first.saturating_add(LOCALS)) })
    });
    let shared = Shared {
        untouched: Untouched::across(blocks),
        next: at(0),
        code: at(1),
        lazy_op: at(2),
        lazy_a: at(3),
        lazy_b: at(4),
        resume,
    };
    let style = Style { compact_exits, shared_bases: true, region: Some(shared) };
    let need = through.first()?.0;
    let mut code = Body::with_capacity(blocks.iter().map(|block| block.nodes.len()).sum::<usize>().saturating_mul(16));
    let mut last = None;
    for (emitted, sketch) in sketches.into_iter().enumerate() {
        let index = order.original(emitted, blocks.len());
        let way = *ways.get(index)?;
        let (count, full) = (sketch.count, sketch.full);
        let Drawn { mut tier, times, size } = sketch.draw(head, room, code, style);
        if index == 0 {
            let mut loaded = [false; 8];
            for block in blocks {
                for (slot, read) in loaded.iter_mut().zip(entry_reads(block, shared.untouched.regs())) {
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
        let guarded = continuation.is_some_and(|plan| plan.returns.contains(&tier.block.start()));
        tier.part_end(shared, blocks, index, Finish { way, count, full, guarded, order });
        code = core::mem::take(&mut tier.code);
        if emitted.checked_add(1) == Some(blocks.len()) {
            tier.code = code;
            tier.region_exit(shared);
            last = Some(size.wrap(head, &tier.code));
            code = Body::default();
        }
    }
    last
}

/// 領域の外へ出る `block` の深さと、`loop` の深さ (関数の一番外が 0)。
const OUT: u32 = 1;
const TOP: u32 = 2;

impl Tier<'_> {
    /// 領域の入口: 表と領域の先頭、速い MXCSR、遅延したフラグの欄を局所変数へ読み、`loop` と、入口でないブロックごとの `block` を開く。
    #[flux_rs::spec(fn(&mut Self, Shared, bool, usize) -> ())]
    fn region_entry(&mut self, shared: Shared, floats: bool, blocks: usize) {
        crate::fast::load_bases(&mut self.code, self.bases);
        if floats {
            self.load_fast_mxcsr();
        }
        if !shared.untouched.flags() {
            for (offset, to) in [(abi::LAZY_OP, shared.lazy_op), (abi::LAZY_A, shared.lazy_a), (abi::LAZY_B, shared.lazy_b)] {
                self.konst(0);
                self.op(Instruction::I32Load(at_state(offset)));
                self.op(Instruction::LocalSet(to));
            }
        }
        self.op(Instruction::Block(BlockType::Empty));
        self.op(Instruction::Loop(BlockType::Empty));
        for _ in 1..blocks {
            self.op(Instruction::Block(BlockType::Empty));
        }
        if let Some(Resume { local: Some(local), label, .. }) = shared.resume {
            self.op(Instruction::LocalGet(local));
            self.konst(0);
            self.op(Instruction::LocalSet(local));
            self.op(Instruction::BrIf(self.label(label)));
        }
    }

    /// 深さ `level` の `block` の終わりか `loop` の頭への `br` の番号。
    const fn label(&self, level: u32) -> u32 {
        self.code.depth().saturating_sub(level)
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
        crate::plan::short_of(self, count, true);
        self.op(Instruction::If(BlockType::Empty));
        self.region_leave(shared, None, 0, Code::Short);
        self.op(Instruction::End);
        self.load_halves();
        self.x87_entry();
        self.mmx_entry();
        self.steps(times)
    }

    /// 逆向きに分岐する条件。使う所に書く式だけを扱うので、既に計算する値を計算し直さない。
    /// 簡約できたら逆向きの条件を積んで true、他は元の条件を積んで false。
    #[flux_rs::spec(fn(&mut Self, Value) -> bool)]
    fn inverted_condition(&mut self, value: Value) -> bool {
        if self.inline.get(value.index()).copied().unwrap_or(false)
            && let Some(other) = inverse_operand(self.block, value)
        {
            self.value(other);
            return true;
        }
        self.value(value);
        false
    }

    /// ブロックの終わり: 後の状態を局所変数へ移し、次のブロックへ移る。
    ///
    /// # 契約
    /// - 後: XMM・x87・MMX を記憶へ、レジスタと EFLAGS を局所変数へ書き、`count` を数え、行き先が領域の中ならそのブロックへ、外なら出口へ移る命令を足す @test(joined_programs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数と番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shared, &[Block], usize, Finish) -> ())]
    fn part_end(&mut self, shared: Shared, blocks: &[Block], index: usize, finish: Finish) {
        let Finish { way, count, full, guarded, order } = finish;
        let block = self.block;
        let Some(last) = block.steps.last().copied() else { return };
        self.flush_halves();
        self.x87_flush(Some(last));
        self.mmx_flush(Some(last));
        // 行き先のブロックの深さ: 番号の大きいブロックほど外。
        let level = |target: u32| {
            let at = inside(blocks, index, target)?;
            let emitted = order.emitted(at, blocks.len());
            Some(if at == 0 { TOP } else { TOP.saturating_add(u32::try_from(blocks.len().saturating_sub(emitted)).ok()?) })
        };
        let (yes_level, no_level) = match way {
            Way::Fork(_, yes, no) => (level(yes), level(no)),
            Way::To(_) | Way::Anywhere(_) => (None, None),
        };
        let inverted = match way {
            Way::To(_) => false,
            Way::Fork(value, _, _) if yes_level.is_none() && no_level.is_some() => self.inverted_condition(value),
            Way::Fork(value, _, _) | Way::Anywhere(value) => {
                self.value(value);
                false
            }
        };
        self.carry(shared, last, full);
        self.count_steps(count);
        match way {
            Way::To(target) => self.go(shared, target, level(target)),
            Way::Fork(_, yes, no) => match (yes_level, no_level) {
                (Some(inner), other) => {
                    self.op(Instruction::BrIf(self.label(inner)));
                    self.go(shared, no, other);
                }
                (None, Some(inner)) => {
                    if !inverted {
                        self.op(Instruction::I32Eqz);
                    }
                    self.op(Instruction::BrIf(self.label(inner)));
                    self.go(shared, yes, None);
                }
                (None, None) => {
                    self.op(Instruction::LocalSet(self.status));
                    self.konst(yes);
                    self.konst(no);
                    self.op(Instruction::LocalGet(self.status));
                    self.op(Instruction::Select);
                    self.op(Instruction::LocalSet(shared.next));
                    self.op(Instruction::Br(self.label(OUT)));
                }
            },
            Way::Anywhere(_) => {
                self.op(Instruction::LocalSet(shared.next));
                // 実際の番地は既に読んであり、作用とスタックの状態も移した。
                // 確かめた継続先と等しいときだけ領域の中へ戻る。
                if guarded && let Some(resume) = shared.resume {
                    self.op(Instruction::LocalGet(shared.next));
                    self.konst(resume.target);
                    self.op(Instruction::I32Eq);
                    if let Some(local) = resume.local {
                        self.op(Instruction::LocalTee(local));
                        self.op(Instruction::BrIf(self.label(TOP)));
                    } else {
                        self.op(Instruction::BrIf(self.label(resume.label)));
                    }
                }
                self.op(Instruction::Br(self.label(OUT)));
            }
        }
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
        for ((index, _), value) in REG_SLOTS.into_iter().zip(state.regs) {
            if !holds_entry(block, index, value) {
                self.value(value);
            }
        }
        let (flags, op) = match flags_write(block, &step) {
            FlagsWrite::Unchanged => ([None; 3], None),
            FlagsWrite::Lazy(lazy) if !full => (
                [Some((lazy.a, shared.lazy_a)), Some((lazy.b, shared.lazy_b)), writes_prior(block, lazy).then_some((lazy.prior, ENTRY_FLAGS))],
                Some(lazy.op.code()),
            ),
            FlagsWrite::Lazy(_) | FlagsWrite::Value(_) => ([Some((state.flags, ENTRY_FLAGS)), None, None], Some(0)),
        };
        for (value, _) in flags.into_iter().flatten() {
            self.value(value);
        }
        for (_, target) in flags.into_iter().rev().flatten() {
            self.op(Instruction::LocalSet(target));
        }
        for ((index, _), value) in REG_SLOTS.into_iter().zip(state.regs).rev() {
            if !holds_entry(block, index, value) {
                self.op(Instruction::LocalSet(ENTRY.saturating_add(index)));
            }
        }
        if let Some(op) = op {
            self.konst(op);
            self.op(Instruction::LocalSet(shared.lazy_op));
        }
    }

    /// 実行した命令の数へ `count` を足す。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn count_steps(&mut self, count: u32) {
        if count == 0 {
            return;
        }
        self.op(Instruction::LocalGet(DONE));
        self.op(Instruction::I64Const(i64::from(count)));
        self.op(Instruction::I64Add);
        self.op(Instruction::LocalSet(DONE));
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
        self.count_steps(steps);
        if code != Code::Next {
            self.op(Instruction::I32Const(code.number()));
            self.op(Instruction::LocalSet(shared.code));
        }
        self.op(Instruction::Br(self.label(OUT)));
    }

    /// アドレス `target` へ移る: 領域の中の深さ `level` があれば `br`、無ければ外へ出る。
    #[flux_rs::spec(fn(&mut Self, Shared, u32, Option<u32>) -> ())]
    fn go(&mut self, shared: Shared, target: u32, level: Option<u32>) {
        let level = level.unwrap_or_else(|| {
            self.konst(target);
            self.op(Instruction::LocalSet(shared.next));
            OUT
        });
        self.op(Instruction::Br(self.label(level)));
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
        if shared.untouched.flags() {
            return;
        }
        for (offset, from) in [(abi::FLAGS, ENTRY_FLAGS), (abi::LAZY_OP, shared.lazy_op), (abi::LAZY_A, shared.lazy_a), (abi::LAZY_B, shared.lazy_b)] {
            self.konst(0);
            self.op(Instruction::LocalGet(from));
            self.op(Instruction::I32Store(at_state(offset)));
        }
    }
}

#[cfg(test)]
mod inverse_tests {
    use super::*;
    use sake_ssa::ir::{Input, Stop};

    #[test]
    fn inversion_uses_only_zero_equality_or_explicit_boolean_complements() {
        let block = Block {
            start: 0,
            end: 0,
            nodes: vec![
                Node::Input(Input::Reg(sake_cpu::Reg::Eax)),
                Node::Const(0),
                Node::Const(1),
                Node::Bin(Bin::Eq, Value(0), Value(1)),
                Node::Bin(Bin::Eq, Value(1), Value(0)),
                Node::Bin(Bin::Xor, Value(3), Value(2)),
                Node::Bin(Bin::Xor, Value(2), Value(4)),
                Node::Bin(Bin::Xor, Value(0), Value(2)),
                Node::Bin(Bin::Eq, Value(0), Value(2)),
                Node::Bin(Bin::Ult, Value(0), Value(2)),
                Node::Bin(Bin::Xor, Value(9), Value(2)),
                Node::Bin(Bin::Slt, Value(0), Value(2)),
                Node::Bin(Bin::Xor, Value(11), Value(2)),
                Node::Wide(Wide::OverU, Value(0), Value(0), Value(2)),
                Node::Bin(Bin::Xor, Value(13), Value(2)),
                Node::Wide(Wide::OverS, Value(0), Value(0), Value(2)),
                Node::Bin(Bin::Xor, Value(15), Value(2)),
            ],
            effects: vec![],
            steps: vec![],
            stop: Stop::Limit,
        };
        for (node, expected) in [
            (3, Some(0)), (4, Some(0)), (5, Some(3)), (6, Some(4)),
            (7, None), (8, None), (10, Some(9)), (12, Some(11)),
            (14, Some(13)), (16, Some(15)), (17, None),
        ] {
            assert_eq!(inverse_operand(&block, Value(node)), expected.map(Value));
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::Order;

    /// 番地順の番号を保ったまま継続先を末尾に置き、他の相対順を変えない。
    #[test]
    fn a_tail_layout_keeps_all_other_indices_in_order() {
        for count in 2..=crate::region::BLOCKS_MOST {
            for tail in 1..count {
                let order = Order { tail: Some(tail) };
                assert_eq!(order.emitted(0, count), 0);
                assert_eq!(order.emitted(tail, count), count.saturating_sub(1));
                for at in 0..count {
                    assert_eq!(order.original(order.emitted(at, count), count), at);
                }
                let others: Vec<_> = (0..count).filter(|at| *at != tail).map(|at| order.emitted(at, count)).collect();
                assert_eq!(others, (0..count.saturating_sub(1)).collect::<Vec<_>>());
            }
        }
    }
}
