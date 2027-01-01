//! 領域のブロックの間の移り方: ブロックの終わりの行き先と、一つの関数の中での `br` の先と、ブロックの境を越えるフラグ。
//! CPU によらず、番地の一語 `W` と持ち上げたブロックだけを見る。
//!
//! 領域の関数の形は次のとおり。ブロックは先頭のアドレスの順に並び、入口が一番低い (確かめて戻る継続先は末尾へ置くこともある
//! [`Order`]):
//!
//! ```text
//! block OUT            ;; 領域の外へ出る
//!   loop TOP           ;; 入口へ戻る
//!     block … block    ;; 入口でないブロックごとに一つ (後に書くブロックほど外)
//!       入口のブロック (64 ビットの、自分へ分岐する他のブロックは、さらに自分だけの `loop` に入る)
//!     end
//!     次のブロック
//!     …
//! end end
//! 出口 (状態を記憶へ書き、次のブロックへつなぐ)
//! ```

use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_ssa::ir::{Block, Node, Value};
use sake_ssa::isa::{Isa, Statepoint, Word};
use wasm_encoder::{BlockType, Instruction};

use crate::divide::Stack;

mod flags;
#[cfg(test)]
pub(crate) use flags::Through;
pub(crate) use flags::flags_through;

/// 領域の外へ出る `block` の深さ (関数の一番外が 0)。
const OUT: u32 = 1;
/// 入口へ戻る `loop` の深さ。
const TOP: u32 = 2;

/// ブロックの終わりの行き先。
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
    /// - 後: 最後の statepoint の次の番地が定数なら To、定数どうしの選択なら Fork、他は Anywhere @test(joined_programs_match_the_reference)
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
    pub(crate) fn targets(self) -> impl Iterator<Item = W> {
        let both = match self {
            Way::To(a) => [Some(a), None],
            Way::Fork(_, a, b) => [Some(a), Some(b)],
            Way::Anywhere(_) => [None; 2],
        };
        both.into_iter().flatten()
    }

    /// 行き先を選ぶ値: Fork の条件か、Anywhere の番地。
    pub(crate) const fn chooser(self) -> Option<Value> {
        match self {
            Way::To(_) => None,
            Way::Fork(value, _, _) | Way::Anywhere(value) => Some(value),
        }
    }
}

/// 継続先を末尾に移す場合の、番地順と書く順の対応。他のブロックの相対順は変えない。
#[derive(Clone, Copy)]
pub(crate) struct Order {
    /// 末尾に書くブロックの、番地順の番号。
    pub(crate) tail: Option<usize>,
}

impl Order {
    /// 番地順で `at` 番のブロックを何番目に書くか。
    pub(crate) const fn emitted(self, at: usize, count: usize) -> usize {
        match self.tail {
            Some(tail) if at == tail => count.saturating_sub(1),
            Some(tail) if at > tail => at.saturating_sub(1),
            _ => at,
        }
    }

    /// `at` 番目に書くブロックの、番地順の番号。
    pub(crate) const fn original(self, at: usize, count: usize) -> usize {
        match self.tail {
            Some(tail) if at == count.saturating_sub(1) => tail,
            Some(tail) if at >= tail => at.saturating_add(1),
            _ => at,
        }
    }
}

/// `from` 番目のブロックから、先頭が `target` のブロックへ領域の中で移れるなら、その番号 (入口か、`from` より後)。
pub(crate) fn inside<M: Isa>(blocks: &[Block<M>], from: usize, target: M::Word) -> Option<usize> {
    // 呼び出し先の写しは同じ先頭がいくつもあるので、`from` より後の一番近いものにする。
    blocks.iter().enumerate().position(|(at, block)| (at == 0 || at > from) && block.start() == target)
}

/// 領域の `loop` と、入口でないブロックごとの `block` を開く。
pub(crate) fn open<S: Stack>(stack: &mut S, blocks: usize) {
    stack.op(Instruction::Block(BlockType::Empty));
    stack.op(Instruction::Loop(BlockType::Empty));
    for _ in 1..blocks {
        stack.op(Instruction::Block(BlockType::Empty));
    }
}

/// 深さ `level` の `block` の終わりか `loop` の頭への `br` の番号。
///
/// # 契約
/// - 前: `level` は開いている構造の数以下 @caller
/// - 後: 今の深さから `level` への相対の番号
pub(crate) fn label<S: Stack>(stack: &S, level: u32) -> u32 {
    stack.depth().saturating_sub(level)
}

/// 外へ出る `br`。
pub(crate) fn out<S: Stack>(stack: &mut S) {
    let to = label(stack, OUT);
    stack.op(Instruction::Br(to));
}

/// `loop` の頭へ戻る、条件つきの `br`。
pub(crate) fn again_if<S: Stack>(stack: &mut S) {
    let to = label(stack, TOP);
    stack.op(Instruction::BrIf(to));
}

/// 番地順で `at` 番のブロックの、`br` の先の深さ。入口は `loop`、他は後に書くブロックほど外。
pub(crate) fn level(blocks: usize, at: usize, order: Order) -> u32 {
    if at == 0 {
        return TOP;
    }
    let after = blocks.saturating_sub(order.emitted(at, blocks));
    TOP.saturating_add(u32::clamped(after))
}

/// 一つのブロックの終わりの行き先のうち、領域の中のものの深さ。
#[derive(Clone, Copy)]
pub(crate) struct Branches {
    /// To の行き先か、Fork の一つ目。
    yes: Option<u32>,
    /// Fork の二つ目。
    no: Option<u32>,
}

impl Branches {
    /// `index` 番目のブロックから `way` で移る先。
    pub(crate) fn of<M: Isa>(blocks: &[Block<M>], index: usize, way: Way<M::Word>, order: Order) -> Branches {
        let to = |target: M::Word| inside(blocks, index, target).map(|at| level(blocks.len(), at, order));
        match way {
            Way::To(a) => Branches { yes: to(a), no: None },
            Way::Fork(_, a, b) => Branches { yes: to(a), no: to(b) },
            Way::Anywhere(_) => Branches { yes: None, no: None },
        }
    }

    /// 行き先のうち `own` (このブロックの先頭) を、深さ `depth` のこのブロックだけの `loop` への分岐にする。
    pub(crate) fn again<W: Word>(self, way: Way<W>, own: W, depth: u32) -> Branches {
        match way {
            Way::To(a) => Branches { yes: if a == own { Some(depth) } else { self.yes }, no: self.no },
            Way::Fork(_, a, b) => Branches { yes: if a == own { Some(depth) } else { self.yes }, no: if b == own { Some(depth) } else { self.no } },
            Way::Anywhere(_) => self,
        }
    }

    /// 二つ目の行き先だけが領域の中か。そのときは条件を逆にして分岐する。
    pub(crate) const fn inverts(self) -> bool {
        self.yes.is_none() && self.no.is_some()
    }
}

/// 番地を確かめて移る継続先。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Resume<W> {
    /// 継続先の番地。
    pub(crate) target: W,
    /// 継続先のブロックの `br` の先の深さ。
    pub(crate) label: u32,
    /// 末尾へ置けず、`loop` の頭を通って移る場合の、再開の印の局所変数。
    pub(crate) local: Option<u32>,
}

/// 領域を出るときや移るときに使う局所変数と、ブロックの終わりで積んだものの形。
#[derive(Clone, Copy)]
pub(crate) struct Exit<W> {
    /// 次の番地。
    pub(crate) next: u32,
    /// i32 の作業用。
    pub(crate) status: u32,
    /// Fork の条件を逆にして積んだか。
    pub(crate) inverted: bool,
    /// このブロックの復帰が確かめて移る継続先。
    pub(crate) resume: Option<Resume<W>>,
}

/// 番地 `word` を積む命令。
fn constant<W: Word>(word: W) -> Instruction<'static> {
    if W::BITS == 64 { Instruction::I64Const(word.long().cast_signed()) } else { Instruction::I32Const(word.low().cast_signed()) }
}

/// ブロックの終わりから `way` へ移る。Fork の条件 (i32) か Anywhere の番地は、スタックの上にある。
///
/// # 契約
/// - 前: ブロックの後の状態は局所変数にあり、`branches` は同じブロックと `way` の [`Branches::of`] @caller
/// - 後: 行き先が領域の中のブロックならそこへの br、確かめた継続先と同じ番地ならそこへ、他は次の番地を `exit.next` に置いて外への br を足す @test(joined_programs_match_the_reference) @test(guarded_call_continuations_keep_actual_stack_faults_flags_and_budget)
pub(crate) fn go<W: Word, S: Stack>(stack: &mut S, way: Way<W>, branches: Branches, exit: Exit<W>) {
    let to = |stack: &mut S, target: W, level: Option<u32>| {
        let level = level.absent_with(Absent::Omitted, || {
            stack.op(constant(target));
            stack.op(Instruction::LocalSet(exit.next));
            OUT
        });
        let br = label(stack, level);
        stack.op(Instruction::Br(br));
    };
    match way {
        Way::To(target) => to(stack, target, branches.yes),
        Way::Fork(_, yes, no) => match (branches.yes, branches.no) {
            (Some(inner), other) => {
                let br = label(stack, inner);
                stack.op(Instruction::BrIf(br));
                to(stack, no, other);
            }
            (None, Some(inner)) => {
                if !exit.inverted {
                    stack.op(Instruction::I32Eqz);
                }
                let br = label(stack, inner);
                stack.op(Instruction::BrIf(br));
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
            // 実際の番地は既に読んであり、作用とスタックの状態も移した。確かめた継続先と等しいときだけ領域の中へ戻る。
            if let Some(resume) = exit.resume {
                stack.op(Instruction::LocalGet(exit.next));
                stack.op(constant(resume.target));
                stack.op(if W::BITS == 64 { Instruction::I64Eq } else { Instruction::I32Eq });
                if let Some(local) = resume.local {
                    stack.op(Instruction::LocalTee(local));
                    again_if(stack);
                } else {
                    let br = label(stack, resume.label);
                    stack.op(Instruction::BrIf(br));
                }
            }
            out(stack);
        }
    }
}

#[cfg(test)]
mod tests;
