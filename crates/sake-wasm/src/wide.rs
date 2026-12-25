//! 64 ビットの CPU のブロック (sake-ssa の `Block<M>`、`M` は [`Target`]) から Wasm を作る。
//!
//! 32 ビットの最適化の段 ([`crate::tier`]) と同じ考えで作る:
//!
//! - 作用と最後の statepoint が使う値だけを本筋で計算し、途中の statepoint の値は抜ける枝の中で計算する。
//! - 一度だけ使う演算と定数は、使う所で式のまま書く。
//! - 分岐でつながるブロックは一つの関数にまとめ、状態を局所変数に置いたまま移る ([`region`])。先頭へ戻る一つのブロックも同じ形で、
//!   実行量が残る間は module の中で周を続ける。
//! - 遅延したフラグは演算と引数を状態の記憶へ置き、EFLAGS の要るブロックが入口で作る。
//!
//! 違うのは抜け方である。命令が完了しないとき (アクセスの失敗、割り算の例外、正準でない分岐先) は、理由を記憶へ書かず、
//! その命令の前の状態で [`Code::Interpret`] を返す。続きを受け取った側が、その命令を参照実行器で実行して理由を得る。
//! 失敗の途中の状態 (CALL が飛び先の前に積んだ番地など) を二か所に書かないためである。
//!
//! module は記憶 `env.state` ([`abi`])・`env.guest` (速い経路の表と領域、[`fast`]) と、関数 `env.load`・`env.store`・
//! `env.compute` ([`Far`])・`env.chain` ([`crate::chain::wide_module`]) を import し、`run(budget: i64) -> i32` を export する。
//! 返り値は [`Code`] の番号。ブロックを選んで動かすのは [`dispatch`]。

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::vector::Packed;
use sake_ssa::ir::{Bin, Block, Kind, Node, Step, V128, Value, Wide};
use sake_ssa::isa::{Entry, Isa, LazyFlags, Statepoint, Word};
use wasm_encoder::{BlockType, Instruction};

use crate::abi::Code;
use crate::body::Body;
use crate::plan::{alloc_flags, inlined_with_uses, loaded_nodes, order, reach};
use crate::ways::Way;

pub mod abi;
pub mod adapter;
pub mod arm64;
pub mod dispatch;
mod fast;
pub mod head;
mod places;
mod region;
mod vector;
mod writer;
pub mod x64;

use self::places::{Places, Room};
use self::writer::Writer;

/// 作用の、Wasm にするときの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// `size` だけ読む (上は 0)。値を返す。
    Load {
        /// 大きさ。
        size: Size,
        /// 番地。
        addr: Value,
    },
    /// 16 バイト読む。128 ビットの値を返す。
    LoadVector {
        /// 番地。
        addr: Value,
    },
    /// 一度に書く。
    Store {
        /// 番地。
        addr: Value,
        /// 値。
        data: Data,
        /// あれば、0 でないときだけ書く (書かないときは、書ける番地かも確かめない)。
        when: Option<Value>,
    },
    /// 0 でなければ命令は完了しない。
    Leave {
        /// 条件。
        when: Value,
    },
}

/// 一度に書く値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    /// 値の下位の、大きさの分。
    One(Size, Value),
    /// 続く 8 バイト二つ (番地の小さい側から)。全てを書くか、何も書かない。
    Two([Value; 2]),
    /// 128 ビットの値。
    Vector(V128),
    /// 続く 128 ビットの値二つ (番地の小さい側から)。全てを書くか、何も書かない。
    Pair([V128; 2]),
}

/// 一つの値の読み書きの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// 1 バイト。
    B1,
    /// 2 バイト。
    B2,
    /// 4 バイト。
    B4,
    /// 8 バイト。
    B8,
}

impl Size {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8 のどれか @flux @test(x64_modules_run_the_same_as_the_reference)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v == 1 || v == 2 || v == 4 || v == 8})]
    pub const fn bytes(self) -> u32 {
        match self {
            Size::B1 => 1,
            Size::B2 => 2,
            Size::B4 => 4,
            Size::B8 => 8,
        }
    }
}

/// Wasm にできる 64 ビットの CPU (一語は 64 ビット。[`module`] がコンパイルのときに確かめる)。
pub trait Target: Isa {
    /// 命令の後の状態のうち、フラグと次の番地の他の (入口の状態, 値) の列。
    type Outs: Iterator<Item = (Self::Input, Value)>;
    /// 一語の入口の状態の欄の数。一語の欄は初めに並ぶ。
    const WORDS: u32;
    /// 入口の状態の欄の数 ([`Target::slot`] の値の上限)。128 ビットの入口の状態は続く欄を二つ使う。
    const SLOTS: u32;
    /// 番地の上の 8 ビット (札) を、CPU が読み書きの番地に使わないか。使わないなら、頁の表に無い番地は札を除いて import へ渡す。
    const TAGS: bool;
    /// 入口の状態 `input` を置く、状態の記憶の欄の番号 ([`abi::slot`])。128 ビットなら二つのうちの初めのもの。
    ///
    /// # 契約
    /// - 後: 入口の状態ごとに違う、[`Target::SLOTS`] 未満 (一語なら [`Target::WORDS`] 未満) の番号 @test(x64_modules_run_the_same_as_the_reference)
    ///
    /// 篩型で絞らない: 上限は CPU の種類ごとの定数で、特性の篩型には書けない
    fn slot(input: Self::Input) -> u32;
    /// 命令の後の状態の、フラグと次の番地の他の値。
    ///
    /// # 契約
    /// - 後: 命令が変えうる入口の状態ごとに一度ずつ、その値 @test(x64_modules_run_the_same_as_the_reference)
    fn outs(state: Self::State) -> Self::Outs;
    /// 作用の形。
    ///
    /// # 契約
    /// - 後: `effect` と同じ意味の [`Act`] @test(x64_modules_run_the_same_as_the_reference)
    fn act(effect: Self::Effect) -> Act;
    /// 128 ビットの値の演算の形。
    ///
    /// # 契約
    /// - 後: `op` と同じ演算 @test(every_vector_operation_runs_the_same_in_wasm)
    fn packed(op: Self::Lanes) -> Packed;
}

/// Wasm の一つの命令では書けない演算。ブロックは `env.compute(番号, a, b, c)` で呼び、答え ([`answer`]) は sake-ssa の
/// 評価と同じ関数が作る (意味を二か所に書かない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Far {
    /// 符号つきの積 a × b の上位の一語。
    MulHigh,
    /// 符号なしの積 a × b の上位の一語。
    MulHighU,
    /// 二語 a:b を c で割る演算。
    Wide(Wide),
    /// 遅延したフラグ (演算の番号)。a と b が引数、c が前の EFLAGS。
    Flags(u32),
}

/// [`Far::Wide`] の最初の番号。
const WIDE: u32 = 2;
/// [`Far::Flags`] の番号に足す数。
const FLAGS: u32 = 64;

impl Far {
    /// 番号。
    ///
    /// # 契約
    /// - 後: 演算ごとに違う番号 @test(far_codes_round_trip)
    ///
    /// 篩型で絞らない: 番号はどの値でも (違うことだけが要る)
    #[must_use]
    pub fn code(self) -> u32 {
        match self {
            Far::MulHigh => 0,
            Far::MulHighU => 1,
            Far::Wide(op) => (WIDE..).zip(Wide::ALL).find(|(_, other)| *other == op).map_or(u32::MAX, |(code, _)| code),
            Far::Flags(op) => op.saturating_add(FLAGS),
        }
    }

    /// 番号 `code` の演算。
    ///
    /// # 契約
    /// - 拒む: 演算の番号でなければ `None`
    /// - 後: [`Far::code`] の逆 @test(far_codes_round_trip)
    ///
    /// 篩型で絞らない: 番号はどの値でも (知らない番号は拒む)
    #[must_use]
    pub fn from_code(code: u32) -> Option<Far> {
        match code {
            0 => Some(Far::MulHigh),
            1 => Some(Far::MulHighU),
            FLAGS.. => code.checked_sub(FLAGS).map(Far::Flags),
            WIDE..FLAGS => (WIDE..).zip(Wide::ALL).find(|(other, _)| *other == code).map(|(_, op)| Far::Wide(op)),
        }
    }
}

/// `env.compute(code, a, b, c)` の答え。
///
/// # 契約
/// - 拒む: 演算の番号でなければ `None`
/// - 後: sake-ssa の評価と同じ値 @test(x64_modules_run_the_same_as_the_reference)
///
/// 篩型で絞らない: 引数はどの値でも (演算は全ての値で定まる)
#[must_use]
pub fn answer<M: Target>(code: u32, a: u64, b: u64, c: u64) -> Option<u64> {
    match Far::from_code(code)? {
        Far::MulHigh => Some(Bin::MulHigh.apply(a, b)),
        Far::MulHighU => Some(Bin::MulHighU.apply(a, b)),
        Far::Wide(op) => Some(op.apply(a, b, c)),
        Far::Flags(op) => {
            let prior = u32::try_from(c & u64::from(u32::MAX)).ok()?;
            Some(u64::from(M::LazyOp::from_code(op)?.flags(a, b, prior)))
        }
    }
}

/// 先頭のアドレスの順に並んだブロック `blocks` (最初が入口) の module。一つだけで先頭へ戻らなければブロックの module、他は領域
/// ([`region`]) の module。
///
/// # 契約
/// - 前: 先頭は昇順 @caller
/// - 拒む: 約束の成り立たないブロックか、命令の無いブロックがあるか、ブロックが無いか、数が 32 ビットに収まらなければ `None`
/// - 後: 状態の記憶とゲストの記憶だけを通して、完了する命令を参照実行器と同じに実行する module。命令が完了しないならその命令の前の状態で Interpret、ブロックの命令の分の実行量が無ければそのブロックの入口で Short、命令のバイトを書き換えたらその命令の後で、最後の命令まで実行したらその後で、次の番地へ `env.chain` で移る @test(x64_modules_run_the_same_as_the_reference) @test(an_x64_loop_runs_many_rounds_in_one_call) @test(x64_runs_match_the_reference_at_every_budget)
///
/// 篩型で絞らない: 整数を受け取らず返さない (module のバイト列を作るだけ)
#[must_use]
#[flux_rs::spec(fn<M>(&head::Head, &[Block<M>]) -> Option<Vec<u8>>)]
pub fn module<M: Target>(head: &head::Head, blocks: &[Block<M>]) -> Option<Vec<u8>> {
    const { assert!(<M::Word as Word>::BITS == 64, "値はどれも i64 の局所変数に置く") };
    let mut ways: Vec<Way<M::Word>> = Vec::with_capacity(blocks.len());
    for block in blocks {
        ways.push(Way::of(block)?);
    }
    if blocks.len() == 1
        && let (Some(block), Some(way)) = (blocks.first(), ways.first())
        && !goes_to(*way, block.start())
    {
        return straight(head, block);
    }
    region::module(head, blocks, &ways)
}

/// 終わり `way` が番地 `start` へ移りうるか。
///
/// # 契約
/// - 後: 行き先の番地のどれかが `start` なら真 @test(a_wide_loop_of_many_blocks_is_one_module)
fn goes_to<W: Word + PartialEq + Copy>(way: Way<W>, start: W) -> bool {
    for target in way.targets() {
        if target == start {
            return true;
        }
    }
    false
}

/// 先頭へ戻らない一つのブロック `block` の module。抜け道ごとに、入口から変わった状態を記憶へ書く。
///
/// # 契約
/// - 拒む: [`module`] と同じ
/// - 後: [`module`] と同じ @test(x64_modules_run_the_same_as_the_reference)
fn straight<M: Target>(head: &head::Head, block: &Block<M>) -> Option<Vec<u8>> {
    let last = *block.steps.last()?;
    let sketch = Sketch::new(block, Some(last.after().next()), false)?;
    let reads_flags = sketch.reads(M::Input::FLAGS);
    let needs = |input: M::Input| sketch.reads(input);
    let room = Room::new::<M>(needs).with(sketch.values);
    let entries: Vec<M::Input> = M::Input::all().filter(|input| needs(*input)).collect();
    let count = sketch.count;
    let mut writer = sketch.draw(&room, Body::with_capacity(block.nodes.len().saturating_mul(16)), None)?;
    writer.begin(!block.effects.is_empty(), &entries);
    if reads_flags {
        writer.materialize_flags();
    }
    crate::plan::short_of(&mut writer, count, false);
    writer.op(Instruction::If(BlockType::Empty));
    writer.exit(None, 0, Code::Short);
    writer.op(Instruction::End);
    writer.steps()?;
    writer.depart(&last, count);
    writer.op(Instruction::End);
    room.wrap::<M>(head, &writer.code)
}

/// ブロックの本体を書く前に分かること。
struct Sketch<'a, M: Target> {
    block: &'a Block<M>,
    times: Vec<u32>,
    /// 命令の数。
    count: u32,
    /// 本筋で計算する値を、決まる時の順に並べたもの。
    order: Vec<usize>,
    /// 使う所で式のまま書く値。
    inline: Vec<bool>,
    /// 本筋か、どれかの抜け道で要る値。
    reached: Vec<bool>,
    /// 欄の番号ごとの、要る値の中に入口の状態の値があるか。
    read_slots: Vec<bool>,
    /// 局所変数に置く値の、一語と 128 ビットの数。
    values: (u32, u32),
}

impl<'a, M: Target> Sketch<'a, M> {
    /// `more` は最後の状態の値の他に終わりで一度ずつ要る値を足し、`full` なら最後のフラグの値そのものも要る。
    ///
    /// # 契約
    /// - 拒む: 約束の成り立たないブロックか、命令が無いか、数が 32 ビットに収まらなければ `None`
    /// - 後: 作用と最後の状態と `more` に要る値を時の順に本筋で計算する見通し @test(x64_modules_run_the_same_as_the_reference)
    fn new(block: &'a Block<M>, more: Option<Value>, full: bool) -> Option<Sketch<'a, M>> {
        let times = block.checked_times()?;
        let last = block.steps.last()?;
        let count = u32::try_from(block.steps.len()).ok()?;
        let mut roots = uses(block, last);
        roots.extend(full.then_some(last.after().flags()));
        roots.extend(more);
        let operands = || block.effects.iter().flat_map(|effect| sake_ssa::isa::Action::operands(*effect));
        let mut main = alloc_flags(block.nodes.len());
        reach(block, operands().chain(roots.iter().copied()), &mut main);
        // 割り算は引数を二度以上使うので、引数を式のまま書くと、続く割り算のたびに式が増えていく。
        let divided = block.nodes.iter().flat_map(|node| if let Node::Wide(_, hi, lo, divisor) = *node { [Some(hi), Some(lo), Some(divisor)] } else { [None; 3] }).flatten();
        let inline = inlined_with_uses(block, &main, operands().chain(divided), roots.iter().copied());
        let mut reached = exits_reach(block);
        for (slot, main) in reached.iter_mut().zip(&main) {
            *slot |= *main;
        }
        let mut values = (0u32, 0u32);
        for ((node, kind), used) in block.nodes.iter().zip(block.kinds()).zip(reached.iter().zip(&inline).map(|(reached, inline)| *reached && !*inline)) {
            if used && !matches!(node, Node::Input(_)) {
                let slot = match kind {
                    Kind::Word => &mut values.0,
                    Kind::Vector => &mut values.1,
                };
                *slot = slot.checked_add(1)?;
            }
        }
        let order = order(&main, &times);
        let read_slots = input_read_slots(block, &reached);
        Some(Sketch { block, times, count, order, inline, reached, read_slots, values })
    }

    /// 要る値の中に、入口の状態 `input` の値があるか。
    ///
    /// # 契約
    /// - 後: 本筋か抜け道で要る値のどれかが `input` の入口の値なら真
    fn reads(&self, input: M::Input) -> bool {
        usize::try_from(M::slot(input)).ok().and_then(|at| self.read_slots.get(at)) == Some(&true)
    }

    /// 局所変数の割り当て `room` で、`code` の続きへ本体を書く道具。`region` は領域の中のブロックなら、その領域。
    ///
    /// # 契約
    /// - 前: `room` はこの見通しの値の数を含む @caller
    /// - 拒む: 局所変数の番号が 32 ビットに収まらなければ `None`
    /// - 後: まだ何も計算していない道具 @test(x64_modules_run_the_same_as_the_reference)
    fn draw(self, room: &Room, code: Body, region: Option<&'a region::Shared<M>>) -> Option<Writer<'a, M>> {
        let Sketch { block, times, order, inline, reached, .. } = self;
        let loaded = loaded_nodes(block);
        let used: Vec<bool> = reached.iter().zip(&inline).map(|(reached, inline)| *reached && !*inline).collect();
        let places = Places::new(block, &used, room)?;
        Some(Writer { block, places, code, done: alloc_flags(block.nodes.len()), times, order, next: 0, need: Vec::new(), pending: Vec::new(), inline, loaded, region })
    }
}

/// 命令 `step` の後の状態のうち、入口から変わったもの (次の番地の他) を書くのに要る値。
///
/// # 契約
/// - 後: 入口の値のまま残る欄の他の状態の値と、フラグの書き方 (flags_write) が使う値
pub(crate) fn uses<M: Target>(block: &Block<M>, step: &Step<M>) -> Vec<Value> {
    let mut used: Vec<Value> = changes(block, step).into_iter().map(|(_, value)| value).collect();
    match flags_write(block, step) {
        FlagsWrite::Unchanged => {}
        FlagsWrite::Lazy(lazy) => {
            used.extend([lazy.a, lazy.b]);
            if writes_prior(block, lazy) {
                used.push(lazy.prior);
            }
        }
        FlagsWrite::Value(value) => used.push(value),
    }
    used
}

/// 欄 `input` の値が入口の値そのものでないか。
fn changed_input<M: Target>(block: &Block<M>, input: M::Input, value: Value) -> bool {
    block.node(value) != Some(Node::Input(input))
}

/// 命令 `step` の後の状態のうち、ブロックの入口から変わった欄 (フラグと次の番地の他) とその値。
///
/// # 契約
/// - 後: 値が入口の値そのものでない (入口の状態, 値) の列 @test(x64_modules_run_the_same_as_the_reference)
pub(crate) fn changes<M: Target>(block: &Block<M>, step: &Step<M>) -> Vec<(M::Input, Value)> {
    let mut changed = Vec::new();
    for (input, value) in M::outs(step.after()) {
        if changed_input(block, input, value) {
            changed.push((input, value));
        }
    }
    changed
}

/// 作用か、どれかの命令の後の状態を書くのに要る値。
///
/// # 契約
/// - 後: 値ごとに、作用と、全ての命令の後の状態と次の番地を書くのに要る値から辿れれば真
///
/// 篩型で絞らない: 印の表を作るだけ
#[flux_rs::spec(fn<M>(&Block<M>) -> Vec<bool>)]
fn exits_reach<M: Target>(block: &Block<M>) -> Vec<bool> {
    let mut reached = alloc_flags(block.nodes.len());
    let operands = block.effects.iter().flat_map(|effect| sake_ssa::isa::Action::operands(*effect));
    reach(block, operands.chain(block.steps.iter().flat_map(|step| uses(block, step).into_iter().chain([step.after().next()]))), &mut reached);
    reached
}

/// 印のある入口の状態を、欄の番号の表に一度だけ集める。
/// Target::slot は入口の状態ごとに異なる番号なので、各欄を探すために値の表を再走査しない。
fn input_read_slots<M: Target>(block: &Block<M>, reached: &[bool]) -> Vec<bool> {
    let mut slots: Vec<bool> = (0..M::SLOTS).map(|_| false).collect();
    for (node, reached) in block.nodes.iter().zip(reached) {
        if *reached && let Node::Input(input) = *node
            && let Ok(at) = usize::try_from(M::slot(input))
            && let Some(slot) = slots.get_mut(at) {
            *slot = true;
        }
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;
    use sake_ssa::arm64::Arm64;
    use sake_ssa::ir::Stop;
    use sake_ssa::x64::X64;

    fn check_input_reads<M: Target>() {
        let mut nodes: Vec<_> = M::Input::all().map(Node::Input).collect();
        nodes.push(Node::Const(M::Word::from(0u32)));
        nodes.extend(M::Input::all().map(Node::Input));
        let block = Block::<M> { start: M::Word::from(0u32), end: M::Word::from(0u32), nodes, effects: Vec::new(), steps: Vec::new(), stop: Stop::Undecodable };
        for seed in 0..128usize {
            let len = if seed == 0 { 0 } else { seed.min(block.nodes.len()) };
            let reached: Vec<_> = (0..len).map(|at| (at.wrapping_mul(17).wrapping_add(seed)) % 5 < 2).collect();
            let slots = input_read_slots(&block, &reached);
            for input in M::Input::all() {
                let scanned = block.nodes.iter().zip(&reached).any(|(node, reached)| *reached && *node == Node::Input(input));
                assert_eq!(usize::try_from(M::slot(input)).ok().and_then(|at| slots.get(at)) == Some(&true), scanned);
            }
        }
    }

    #[test]
    fn input_read_slots_match_the_per_input_scan() {
        check_input_reads::<X64>();
        check_input_reads::<Arm64>();
    }
}
