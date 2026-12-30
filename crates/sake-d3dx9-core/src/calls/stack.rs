//! ID3DXMatrixStack。行列はプロセスのヒープのブロックに置き (ゲストは GetTop の番地を読み書きする)、段と容量と掛ける向きの規則は
//! [`crate::stack`] にある。ブロックと区画は頼んで取る。

use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Math, read_words, refused};
use crate::address::Stride;
use crate::cases::D3dx9Case;
use crate::stack::{self as rules, ENTRY_BYTES, Levels};

mod methods;
#[cfg(test)]
mod tests;
mod transforms;

pub use methods::*;
pub use transforms::*;

/// S_OK。
const S_OK: u32 = 0;
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;

/// 一つのスタック。
#[derive(Clone, Copy, Debug, Save)]
pub struct Stack {
    /// ヒープから取ったブロック。
    block: u32,
    /// ブロックの中の、底の行列の番地 (16 の境)。
    base: u32,
    /// 今の段。
    depth: u32,
    /// 入る行列の個数。
    capacity: u32,
}

impl Stack {
    const fn levels(self) -> Levels {
        Levels { depth: self.depth, capacity: self.capacity }
    }

    /// 段 `depth` の行列の番地。
    fn entry(self, depth: u32) -> Result<Va, Halt> {
        Stride { base: self.base, step: ENTRY_BYTES }.checked(depth).map(Va::new).ok_or(Halt::Broken(Broken::State("ID3DXMatrixStack の行列の番地")))
    }
}

/// 区画の番地からのスタックと、その参照の数。
#[derive(Debug, Default, Save)]
pub struct Stacks(BTreeMap<u32, (u32, Stack)>);

impl Stacks {
    /// 区画 `this` のスタック。
    fn found(&self, this: ComObject) -> Result<Stack, Halt> {
        self.0.get(&this.0).map(|(_, stack)| *stack).ok_or_else(|| refused(D3dx9Case::NotMatrixStack))
    }

    /// 区画 `this` のスタックと参照の数の書き換えられる形。
    fn counted(&mut self, this: ComObject) -> Result<&mut (u32, Stack), Halt> {
        self.0.get_mut(&this.0).ok_or_else(|| refused(D3dx9Case::NotMatrixStack))
    }

    /// 参照を一つ増やし、増やした後の数。
    fn add(&mut self, this: ComObject) -> Result<u32, Halt> {
        let (refs, _) = self.counted(this)?;
        *refs = refs.checked_add(1).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        Ok(*refs)
    }
}

/// スタックの方法の借りる状態。
pub struct Stacked<'a> {
    /// ゲストのメモリと計算の環境。
    pub math: Math<'a>,
    /// スタックの表。
    pub stacks: &'a mut Stacks,
}

/// スタックの方法が外に頼むこと。
pub enum Need {
    /// この大きさのヒープのブロックを取る。答えは番地。
    Take(u32),
    /// ヒープのブロックを返す。答えは使わない。
    Return(u32),
    /// ID3DXMatrixStack の区画を作る。答えは番地。
    Face,
    /// 区画を返す。答えは使わない。
    Discard(u32),
}

impl Ask for Need {
    type Reply = u32;
}

/// ブロック `block` の行列の並びの始まり。
fn based(block: u32) -> Result<u32, Halt> {
    rules::aligned(block).ok_or(Halt::Exhausted(kome::Resource::BackingBytes))
}

/// `capacity` 個の行列が入るブロックを頼む。
fn take(capacity: u32) -> Result<Need, Halt> {
    rules::block_bytes(capacity).map(Need::Take).ok_or(Halt::Exhausted(kome::Resource::BackingBytes))
}

/// D3DXCreateMatrixStack の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Creating {
    /// ブロックを取る。
    Block {
        /// 出力先。
        out: Va,
    },
    /// 区画を作る。
    Face {
        /// 出力先。
        out: Va,
        /// 取ったブロック。
        block: u32,
    },
}

/// D3DXCreateMatrixStack。旗は使われない。
pub struct CreateStack;

impl Operation for CreateStack {
    type Args = (Flags, Va);
    type State<'a> = Stacked<'a>;
    type Ask = Need;
    type Next = Creating;

    /// # 契約
    /// - 後: 出力先が NULL なら D3DERR_INVALIDCALL。他はブロックを頼む @test(tests::a_stack_lives_from_creation_to_release)
    fn start(_: Stacked<'_>, (_, out): (Flags, Va)) -> Result<Step<Need, Creating>, Halt> {
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        Ok(Step::Ask(take(Levels::default().capacity)?, Creating::Block { out }))
    }

    /// # 契約
    /// - 拒む: ブロックに書けないか出力先に書けなければ access violation
    /// - 後: 単位行列一つの新しいスタックを出力先に書いて S_OK @test(tests::a_stack_lives_from_creation_to_release)
    fn resume(mut state: Stacked<'_>, next: Creating, reply: u32) -> Result<Step<Need, Creating>, Halt> {
        match next {
            Creating::Block { out } => {
                let base = based(reply)?;
                state.math.guest.write(Va::new(base), rules::IDENTITY.map(u32::to_le_bytes).as_flattened())?;
                Ok(Step::Ask(Need::Face, Creating::Face { out, block: reply }))
            }
            Creating::Face { out, block } => {
                let Levels { depth, capacity } = Levels::default();
                state.stacks.0.insert(reply, (1, Stack { block, base: based(block)?, depth, capacity }));
                state.math.guest.write(out, &reply.to_le_bytes())?;
                Ok(Step::Done(Answer::new(S_OK)))
            }
        }
    }
}

/// Push の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Pushing {
    /// 倍の場所のブロックを取る。
    Grow(u32),
    /// 前のブロックを返す。
    Moved(u32, Stack),
}

/// ID3DXMatrixStack::Push。
pub struct Push;

/// 今の段を一つ上に写して、スタックを `grown` にする。
fn pushed(mut state: Stacked<'_>, this: ComObject, grown: Stack) -> Result<Step<Need, Pushing>, Halt> {
    let from = state.stacks.found(this)?.depth;
    let top: [u32; 16] = read_words(&mut state.math.guest, grown.entry(from)?)?;
    state.math.guest.write(grown.entry(grown.depth)?, top.map(u32::to_le_bytes).as_flattened())?;
    state.stacks.counted(this)?.1 = grown;
    Ok(Step::Done(Answer::new(S_OK)))
}

/// 一段積んだ後の段と容量。
fn deeper(stack: Stack) -> Result<Levels, Halt> {
    stack.levels().pushed().ok_or(Halt::Exhausted(kome::Resource::BackingBytes))
}

impl Operation for Push {
    type Args = (ComObject,);
    type State<'a> = Stacked<'a>;
    type Ask = Need;
    type Next = Pushing;

    /// # 契約
    /// - 拒む: スタックでないポインタなら止まる。行列に触れられなければ access violation
    /// - 後: 段が容量に届かなければ今の行列を写した段を一つ積んで S_OK、届けば倍の場所のブロックを頼む @test(tests::a_stack_lives_from_creation_to_release)
    fn start(state: Stacked<'_>, (this,): (ComObject,)) -> Result<Step<Need, Pushing>, Halt> {
        let stack = state.stacks.found(this)?;
        let Levels { depth, capacity } = deeper(stack)?;
        if capacity != stack.capacity {
            return Ok(Step::Ask(take(capacity)?, Pushing::Grow(this.0)));
        }
        pushed(state, this, Stack { depth, ..stack })
    }

    /// # 契約
    /// - 拒む: 行列に触れられなければ access violation
    /// - 後: 行列を新しい場所へ移して前のブロックを返し、一段積んで S_OK @test(tests::a_stack_lives_from_creation_to_release)
    fn resume(mut state: Stacked<'_>, next: Pushing, reply: u32) -> Result<Step<Need, Pushing>, Halt> {
        match next {
            Pushing::Grow(face) => {
                let this = ComObject(face);
                let stack = state.stacks.found(this)?;
                let Levels { depth, capacity } = deeper(stack)?;
                let grown = Stack { block: reply, base: based(reply)?, depth, capacity };
                for level in 0..=stack.depth {
                    let entry: [u32; 16] = read_words(&mut state.math.guest, stack.entry(level)?)?;
                    state.math.guest.write(grown.entry(level)?, entry.map(u32::to_le_bytes).as_flattened())?;
                }
                Ok(Step::Ask(Need::Return(stack.block), Pushing::Moved(face, grown)))
            }
            Pushing::Moved(face, grown) => pushed(state, ComObject(face), grown),
        }
    }
}

/// Release の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Releasing {
    /// ブロックを返す。次に区画を返す。
    Block(u32),
    /// 区画を返す。
    Face,
}

/// ID3DXMatrixStack::Release。
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Stacked<'a>;
    type Ask = Need;
    type Next = Releasing;

    /// # 契約
    /// - 拒む: スタックでないポインタなら止まる
    /// - 後: 参照を一つ減らした残り。0 ならスタックを忘れて行列のブロックと区画を返す @test(tests::a_stack_lives_from_creation_to_release)
    fn start(state: Stacked<'_>, (this,): (ComObject,)) -> Result<Step<Need, Releasing>, Halt> {
        let (refs, stack) = state.stacks.counted(this)?;
        *refs = refs.saturating_sub(1);
        if *refs != 0 {
            return Ok(Step::Done(Answer::new(*refs)));
        }
        let block = stack.block;
        state.stacks.0.remove(&this.0);
        Ok(Step::Ask(Need::Return(block), Releasing::Block(this.0)))
    }

    /// # 契約
    /// - 後: ブロックの次に区画を返して 0 @test(tests::a_stack_lives_from_creation_to_release)
    fn resume(_: Stacked<'_>, next: Releasing, _: u32) -> Result<Step<Need, Releasing>, Halt> {
        Ok(match next {
            Releasing::Block(face) => Step::Ask(Need::Discard(face), Releasing::Face),
            Releasing::Face => Step::Done(Answer::new(0)),
        })
    }
}
