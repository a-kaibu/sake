//! 領域のブロックの間の移り方: ブロックの終わりの行き先と、一つの関数の中での `br` の先、ブロックの境を越えるフラグ。
//! 32 ビットの最適化の段 ([`crate::tier`]) と 64 ビットのブロック ([`crate::wide`]) で同じもの。
//!
//! 領域の関数の形は次のとおり。ブロックは先頭のアドレスの順に並び、入口が一番低い:
//!
//! ```text
//! block OUT            ;; 領域の外へ出る
//!   loop TOP           ;; 入口へ戻る
//!     block … block    ;; 入口でないブロックごとに一つ (番号の大きいブロックほど外)
//!       入口のブロック
//!     end
//!     1 番目のブロック
//!     …
//! end end
//! 出口 (状態を記憶へ書き、次のブロックへつなぐ)
//! ```

use sake_ssa::demand::{FlagsWrite, flags_write};
use sake_ssa::ir::{Block, Node, Value};
use sake_ssa::isa::{Isa, Statepoint, Word};
use wasm_encoder::{BlockType, Instruction};

use crate::divide::Stack;
use crate::plan::DONE;

/// 領域の外へ出る `block` の深さ (関数の一番外が 0)。
const OUT: u32 = 1;
/// 入口へ戻る `loop` の深さ。
const TOP: u32 = 2;

/// ブロックの終わりの行き先。`W` は番地の一語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way<W> {
    /// いつも同じアドレス。
    To(W),
    /// 値が 0 でなければ一つ目、0 なら二つ目。
    Fork(Value, W, W),
    /// 値の指すアドレス。
    Anywhere(Value),
}

impl<W: Word> Way<W> {
    /// 最後の命令の後の行き先。
    ///
    /// # 契約
    /// - 拒む: 命令が無ければ `None`
    /// - 後: 最後の statepoint の次の番地が定数なら To、定数どうしの選択なら Fork、他は Anywhere @test(joined_programs_match_the_reference) @test(joined_x64_programs_match_the_reference)
    pub(crate) fn of<M: Isa<Word = W>>(block: &Block<M>) -> Option<Way<W>> {
        let next = block.steps.last()?.after().next();
        Some(match block.node(next) {
            Some(Node::Const(k)) => Way::To(k),
            Some(Node::Select(c, a, b)) => match (block.constant(a), block.constant(b)) {
                (Some(a), Some(b)) => Way::Fork(c, a, b),
                (None, _) | (_, None) => Way::Anywhere(next),
            },
            Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Wide(..) | Node::Packed(_)) | None => Way::Anywhere(next),
        })
    }

    /// 分かっている行き先。
    ///
    /// # 契約
    /// - 後: To と Fork の定数のアドレス。Anywhere なら空
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(Self) -> _)]
    pub(crate) fn targets(self) -> impl Iterator<Item = W> {
        let both = match self {
            Way::To(a) => [Some(a), None],
            Way::Fork(_, a, b) => [Some(a), Some(b)],
            Way::Anywhere(_) => [None; 2],
        };
        both.into_iter().flatten()
    }

    /// 行き先を選ぶ値: Fork の条件か、Anywhere の番地。
    ///
    /// # 契約
    /// - 後: 行き先が決まっていれば `None`、他は実行のときに見る値
    pub(crate) const fn chooser(self) -> Option<Value> {
        match self {
            Way::To(_) => None,
            Way::Fork(value, _, _) | Way::Anywhere(value) => Some(value),
        }
    }
}

/// `from` 番目のブロックから、先頭が `target` のブロックへ領域の中で移れるなら、その番号。
///
/// # 契約
/// - 前: `blocks` は先頭のアドレスの順 @caller
/// - 拒む: 先頭が `target` のブロックが無いか、入口でなくて `from` より後でなければ `None`
/// - 後: 先頭が `target` のブロックの番号
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn<M>(&[Block<M>], usize, M::Word) -> Option<usize>)]
fn inside<M: Isa>(blocks: &[Block<M>], from: usize, target: M::Word) -> Option<usize> {
    let at = blocks.binary_search_by_key(&target, Block::start).ok()?;
    (at == 0 || at > from).then_some(at)
}

/// ブロックごとの、入口のフラグの要るビットと、最後のフラグの値を次のブロックが読むか。`need` はブロックと、最後のフラグの値を
/// 作るかから、入口のフラグの要るビットを、`status` は遅延しうるビットを返す。
///
/// # 契約
/// - 後: 領域の中のどの道でも、要るビットを入口の局所変数が持つ組: フラグを書かないブロックは次のブロックの要るビットも要り、書くブロックは次が状態フラグを読むなら値そのものを作る @test(joined_programs_match_the_reference) @test(joined_x64_programs_match_the_reference)
///
/// 篩型で絞らない: ビットの集まりはどの値でも (増えるだけなので止まる)
#[flux_rs::spec(fn<M, N>(&[Block<M>], &[Way<M::Word>], u32, N) -> Vec<(u32, bool)>)]
pub(crate) fn flags_through<M: Isa, N: Fn(&Block<M>, bool) -> u32>(blocks: &[Block<M>], ways: &[Way<M::Word>], status: u32, need: N) -> Vec<(u32, bool)> {
    let mut through: Vec<(u32, bool)> = blocks.iter().map(|block| (need(block, false), false)).collect();
    loop {
        let mut changed = false;
        for (from, (block, way)) in blocks.iter().zip(ways).enumerate().rev() {
            let after = way.targets().filter_map(|target| through.get(inside(blocks, from, target)?)).fold(0, |bits, (need, _)| bits | need & status);
            let Some(slot) = through.get_mut(from) else { continue };
            let unchanged = block.steps.last().is_none_or(|last| flags_write(block, last) == FlagsWrite::Unchanged);
            let next = if unchanged {
                (slot.0 | after, false)
            } else if after != 0 && !slot.1 {
                (need(block, true), true)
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

/// 深さ `level` の `block` の終わりか `loop` の頭への `br` の番号。
///
/// # 契約
/// - 前: `level` は開いている構造の数以下 @caller
/// - 後: 今の深さから `level` への相対の番号
///
/// 篩型で絞らない: 深さは書いた命令で決まる
#[flux_rs::spec(fn<S>(&S, u32) -> u32)]
fn label<S: Stack>(stack: &S, level: u32) -> u32 {
    stack.depth().saturating_sub(level)
}

/// 番地 `word` を積む命令。
///
/// # 契約
/// - 後: 番地の幅の定数の命令
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn<W>(W) -> Instruction)]
fn constant<W: Word>(word: W) -> Instruction<'static> {
    if W::BITS == 64 { Instruction::I64Const(word.long().cast_signed()) } else { Instruction::I32Const(word.low().cast_signed()) }
}

/// 領域の `loop` と、入口でないブロックごとの `block` を開く。
///
/// # 契約
/// - 後: 深さ OUT の `block`・TOP の `loop`・`blocks` − 1 個の `block` を足す
/// - 変える: stack
///
/// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn<S>(&mut S, usize) -> ())]
pub(crate) fn open<S: Stack>(stack: &mut S, blocks: usize) {
    stack.op(Instruction::Block(BlockType::Empty));
    stack.op(Instruction::Loop(BlockType::Empty));
    for _ in 1..blocks {
        stack.op(Instruction::Block(BlockType::Empty));
    }
}

/// 領域の外へ出る。
///
/// # 契約
/// - 後: 深さ OUT の `block` の終わりへの br を足す
/// - 変える: stack
pub(crate) fn out<S: Stack>(stack: &mut S) {
    let to = label(stack, OUT);
    stack.op(Instruction::Br(to));
}

/// 実行した命令の数へ `count` を足す。
///
/// # 契約
/// - 後: `count` が 0 でなければ DONE へ足す命令を足す
/// - 変える: stack
///
/// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn<S>(&mut S, u32) -> ())]
pub(crate) fn count_steps<S: Stack>(stack: &mut S, count: u32) {
    if count == 0 {
        return;
    }
    stack.op(Instruction::LocalGet(DONE));
    stack.op(Instruction::I64Const(i64::from(count)));
    stack.op(Instruction::I64Add);
    stack.op(Instruction::LocalSet(DONE));
}

/// 領域を出るときの局所変数。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Exit {
    /// 次の番地。
    pub(crate) next: u32,
    /// i32 の作業用。
    pub(crate) status: u32,
}

/// `index` 番目のブロックの終わりから `way` へ移る。Fork の条件 (i32) か Anywhere の番地は、スタックの上にある。
///
/// # 契約
/// - 前: ブロックの後の状態は局所変数にあり、`blocks` は先頭のアドレスの順 @caller
/// - 後: 行き先が領域の中のブロックならそこへの br、外なら次の番地を `exit.next` に置いて外への br を足す @test(joined_programs_match_the_reference) @test(joined_x64_programs_match_the_reference)
/// - 変える: stack
///
/// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn<M, S>(&mut S, &[Block<M>], usize, Way<M::Word>, Exit) -> ())]
pub(crate) fn go<M: Isa, S: Stack>(stack: &mut S, blocks: &[Block<M>], index: usize, way: Way<M::Word>, exit: Exit) {
    // 行き先のブロックの深さ: 番号の大きいブロックほど外。
    let level = |target: M::Word| {
        let at = inside(blocks, index, target)?;
        Some(if at == 0 { TOP } else { TOP.saturating_add(u32::try_from(blocks.len().saturating_sub(at)).ok()?) })
    };
    let to = |stack: &mut S, target: M::Word, level: Option<u32>| {
        let level = level.unwrap_or_else(|| {
            stack.op(constant(target));
            stack.op(Instruction::LocalSet(exit.next));
            OUT
        });
        let label = label(stack, level);
        stack.op(Instruction::Br(label));
    };
    match way {
        Way::To(target) => to(stack, target, level(target)),
        Way::Fork(_, yes, no) => match (level(yes), level(no)) {
            (Some(inner), other) => {
                let label = label(stack, inner);
                stack.op(Instruction::BrIf(label));
                to(stack, no, other);
            }
            (None, Some(inner)) => {
                stack.op(Instruction::I32Eqz);
                let label = label(stack, inner);
                stack.op(Instruction::BrIf(label));
                to(stack, yes, None);
            }
            (None, None) => {
                stack.op(Instruction::LocalSet(exit.status));
                stack.op(constant(yes));
                stack.op(constant(no));
                stack.op(Instruction::LocalGet(exit.status));
                stack.op(Instruction::Select);
                stack.op(Instruction::LocalSet(exit.next));
                out(stack);
            }
        },
        Way::Anywhere(_) => {
            stack.op(Instruction::LocalSet(exit.next));
            out(stack);
        }
    }
}
