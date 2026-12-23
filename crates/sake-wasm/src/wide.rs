//! 64 ビットの CPU のブロック (sake-ssa の `Block<M>`、`M` は [`Target`]) から Wasm を作る。
//!
//! 32 ビットの最適化の段 ([`crate::tier`]) と同じ考えで作る:
//!
//! - 作用と最後の statepoint が使う値だけを本筋で計算し、途中の statepoint の値は抜ける枝の中で計算する。
//! - 一度だけ使う演算と定数は、使う所で式のまま書く。
//! - 最後の命令がブロックの先頭へ戻るなら、実行量が残る間は module の中で周を続ける。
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
use sake_ssa::ir::{Bin, Block, Node, Step, V128, Value, Wide};
use sake_ssa::isa::{Entry, Isa, LazyFlags, Statepoint, Word};
use wasm_encoder::{BlockType, Instruction};

use crate::abi::Code;
use crate::body::Body;
use crate::plan::{alloc_flags, inlined, loaded_nodes, order, reach, repeats, short_of};

pub mod abi;
pub mod adapter;
pub mod arm64;
pub mod dispatch;
mod fast;
pub mod head;
mod places;
mod vector;
mod writer;
pub mod x64;

use self::places::{Places, WORDS};
use self::writer::{Closing, Writer};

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
    #[flux_rs::spec(fn(Self::Input) -> u32)]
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
    #[flux_rs::spec(fn(Self) -> u32)]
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
    #[flux_rs::spec(fn(u32) -> Option<Far>)]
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
#[flux_rs::spec(fn(u32, u64, u64, u64) -> Option<u64>)]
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

/// ブロック `block` の module。
///
/// # 契約
/// - 拒む: 約束の成り立たないブロックか、命令が一つも無いか、数が 32 ビットに収まらなければ `None`
/// - 後: 状態の記憶とゲストの記憶だけを通して、完了する命令を参照実行器と同じに実行する module。命令が完了しないならその命令の前の状態で Interpret、周の命令の分の実行量が無ければ周の入口で Short、命令のバイトを書き換えたらその命令の後で Next、最後の命令まで実行したら次の番地へ `env.chain` で移る @test(x64_modules_run_the_same_as_the_reference) @test(an_x64_loop_runs_many_rounds_in_one_call)
///
/// 篩型で絞らない: 整数を受け取らず返さない (module のバイト列を作るだけ)
#[must_use]
#[flux_rs::spec(fn<M>(&head::Head, &Block<M>) -> Option<Vec<u8>>)]
pub fn module<M: Target>(head: &head::Head, block: &Block<M>) -> Option<Vec<u8>> {
    const { assert!(<M::Word as Word>::BITS == 64, "値はどれも i64 の局所変数に置く") };
    let times = block.checked_times()?;
    let last = *block.steps.last()?;
    let count = u32::try_from(block.steps.len()).ok()?;
    let loops = repeats(block, last.after().next());
    let kept = kept(block, &last, loops);
    let mut reached = exits_reach(block, &kept);
    let reads_flags = reads(block, &reached, M::Input::FLAGS);
    let closing = if loops { closing(block, &last, reads_flags) } else { Closing::Kept };
    let mut roots = uses(block, &kept, &last);
    if let Closing::Value(value) = closing {
        roots.push(value);
    }
    let operands = || block.effects.iter().flat_map(|effect| sake_ssa::isa::Action::operands(*effect));
    let mut main = alloc_flags(block.nodes.len());
    reach(block, operands().chain(roots.iter().copied()), &mut main);
    // 割り算は引数を二度以上使うので、引数を式のまま書くと、続く割り算のたびに式が増えていく。
    let divided = block.nodes.iter().flat_map(|node| if let Node::Wide(_, hi, lo, divisor) = *node { [Some(hi), Some(lo), Some(divisor)] } else { [None; 3] }).flatten();
    let inline = inlined(block, &main, operands().chain(roots.iter().copied()).chain(divided));
    let loaded = loaded_nodes(block);
    for (slot, main) in reached.iter_mut().zip(&main) {
        *slot |= *main;
    }
    let read_slots = input_read_slots(block, &reached);
    let needs = |input: M::Input| keeps::<M>(&read_slots, input) || if input == M::Input::FLAGS { closing != Closing::Kept } else { !keeps::<M>(&kept, input) };
    let used: Vec<bool> = reached.iter().zip(&inline).map(|(reached, inline)| *reached && !*inline).collect();
    let places = Places::new(block, &used, needs)?;
    let entries: Vec<M::Input> = M::Input::all().filter(|input| needs(*input)).collect();
    let counts = places.counts;
    let mut writer = Writer { block, places, code: Body::with_capacity(block.nodes.len().saturating_mul(16)), done: alloc_flags(block.nodes.len()), order: order(&main, &times), next: 0, need: Vec::new(), pending: Vec::new(), inline, loaded, kept, loops, closing };
    writer.begin(&entries, reads_flags);
    writer.op(Instruction::Block(BlockType::Empty));
    if loops {
        writer.op(Instruction::Loop(BlockType::Empty));
    }
    short_of(&mut writer, count, loops);
    writer.op(Instruction::BrIf(u32::from(loops)));
    let mut before: Option<Step<M>> = None;
    for (index, step) in (0u32..).zip(&block.steps) {
        for k in step.range() {
            writer.advance(&times, k);
            writer.effect(usize::try_from(k).ok()?, before.as_ref(), index, step)?;
        }
        before = Some(*step);
    }
    writer.advance(&times, u32::MAX);
    if loops {
        writer.again(&last, count);
    }
    writer.depart(&last, count);
    if loops {
        writer.op(Instruction::End);
    }
    writer.op(Instruction::End);
    writer.exit(None, 0, Code::Short);
    writer.op(Instruction::End);
    Some(crate::emit::wrap_with(head.bytes(), &writer.code, WORDS, false, counts, (0, 0)))
}

/// 欄ごとに、最後の statepoint が入口の値のまま残すか。周を繰り返さなければ、どの抜け道でも記憶の欄は入口の値なので、全て真。
fn kept<M: Target>(block: &Block<M>, last: &Step<M>, loops: bool) -> Vec<bool> {
    let mut kept: Vec<bool> = (0..M::SLOTS).map(|_| true).collect();
    if loops {
        for (input, value) in M::outs(last.after()) {
            if let Some(slot) = usize::try_from(M::slot(input)).ok().and_then(|at| kept.get_mut(at)) {
                *slot = block.node(value) == Some(Node::Input(input));
            }
        }
    }
    kept
}

/// 命令 `step` の後の状態を記憶へ書くのに要る値。
#[flux_rs::spec(fn<M>(&Block<M>, &[bool], &Step<M>) -> Vec<Value>)]
pub(crate) fn uses<M: Target>(block: &Block<M>, kept: &[bool], step: &Step<M>) -> Vec<Value> {
    let mut used = Vec::new();
    for (input, value) in M::outs(step.after()) {
        if !stays(block, kept, input, value) {
            used.push(value);
        }
    }
    used.push(step.after().next());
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

/// 値 `value` が、記憶の欄 `input` にもうある値か。
#[flux_rs::spec(fn<M>(&Block<M>, &[bool], M::Input, Value) -> bool)]
pub(crate) fn stays<M: Target>(block: &Block<M>, kept: &[bool], input: M::Input, value: Value) -> bool {
    block.node(value) == Some(Node::Input(input)) && keeps::<M>(kept, input)
}

/// 周が入口の状態 `input` の欄を変えないか。
#[flux_rs::spec(fn<M>(&[bool], M::Input) -> bool)]
pub(crate) fn keeps<M: Target>(kept: &[bool], input: M::Input) -> bool {
    usize::try_from(M::slot(input)).ok().and_then(|at| kept.get(at)).copied().unwrap_or(false)
}

/// 作用か、どれかの命令の後の状態を書くのに要る値。
#[flux_rs::spec(fn<M>(&Block<M>, &[bool]) -> Vec<bool>)]
fn exits_reach<M: Target>(block: &Block<M>, kept: &[bool]) -> Vec<bool> {
    let mut reached = alloc_flags(block.nodes.len());
    let operands = block.effects.iter().flat_map(|effect| sake_ssa::isa::Action::operands(*effect));
    reach(block, operands.chain(block.steps.iter().flat_map(|step| uses(block, kept, step))), &mut reached);
    reached
}

/// 印のある値の中に、入口の状態 `input` の値があるか。
#[flux_rs::spec(fn<M>(&Block<M>, &[bool], M::Input) -> bool)]
fn reads<M: Target>(block: &Block<M>, reached: &[bool], input: M::Input) -> bool {
    block.nodes.iter().zip(reached).any(|(node, reached)| *reached && *node == Node::Input(input))
}

/// 印のある入口の状態を、欄の番号の表に一度だけ集める。
/// Target::slot は入口の状態ごとに異なる番号なので、各欄を探すために値の表を再走査しない。
#[flux_rs::spec(fn<M>(&Block<M>, &[bool]) -> Vec<bool>)]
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

/// 周を繰り返すとき、次の周の入口のフラグをどう置くか。
fn closing<M: Target>(block: &Block<M>, last: &Step<M>, reads_flags: bool) -> Closing<M::LazyOp> {
    match flags_write(block, last) {
        FlagsWrite::Unchanged => Closing::Kept,
        FlagsWrite::Lazy(lazy) if !reads_flags && !writes_prior(block, lazy) => Closing::Lazy(lazy),
        FlagsWrite::Lazy(_) | FlagsWrite::Value(_) => Closing::Value(last.after().flags()),
    }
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
                assert_eq!(keeps::<M>(&slots, input), reads(&block, &reached, input));
            }
        }
    }

    #[test]
    fn input_read_slots_match_the_per_input_scan() {
        check_input_reads::<X64>();
        check_input_reads::<Arm64>();
    }
}
