//! GDI+ のメモリの確保 (`GdipAlloc`・`GdipFree`)。
//!
//! Windows は GDI+ だけのヒープから確保し、GDI+ が終わるとヒープごと消す (残ったブロックを返すと落ちる)。渡したブロックを覚えておき、
//! 他のブロックを返す使い方を止める (guest/gdippen.golden)。

use sake_core::end::Broken;
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeSet;
use sake_save::Save;
use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::portable::ByteSize;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::objects::answer;

#[cfg(test)]
mod tests;

/// 確保の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// 渡して返されていないブロック。
    pub blocks: &'a mut BTreeSet<u32>,
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// ブロックを取った。
    Taken,
    /// ブロックを放した。
    Freed(u32),
}

/// ヒープの頼みの結果が、頼んだものと違うときの失敗。
const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("GdipAlloc のブロックの頼みの答えが違う"))
}

/// `GdipAlloc(大きさ)`。
///
/// # 契約
/// - 後: 起きていなければ NULL で、最後のエラーは変えない。確保できなければ NULL で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY。他は 8 の倍数の番地で、大きさは 0 でもよい @test(sake_gdiplus_core::block::calls::tests::a_block_is_taken_and_freed_once)
pub struct Alloc;

impl Operation for Alloc {
    type Args = (ByteSize,);
    type State<'a> = State<'a>;
    type Ask = Heap;
    type Next = Waiting;

    fn start(state: State<'_>, (size,): Self::Args) -> Result<Step<Heap, Waiting>, Halt> {
        Ok(if state.running { Step::Ask(Heap::Take(size.0), Waiting::Taken) } else { Step::Done(Answer::new(0)) })
    }

    fn resume(state: State<'_>, next: Waiting, reply: Heaped) -> Result<Step<Heap, Waiting>, Halt> {
        match (next, reply) {
            (Waiting::Taken, Heaped::Block(Some(block))) => {
                state.blocks.insert(block);
                Ok(Step::Done(Answer::new(block)))
            }
            (Waiting::Taken, Heaped::Block(None)) => Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0))),
            (Waiting::Taken | Waiting::Freed(_), _) => Err(mismatched()),
        }
    }
}

/// `GdipFree(ブロック)`。
///
/// # 契約
/// - 拒む: GdipAlloc が渡して、まだ返していないブロックでなければ `UnknownBlock`
/// - 後: NULL なら何もしない。他はブロックを返す。最後のエラーは変えない @test(sake_gdiplus_core::block::calls::tests::a_block_is_taken_and_freed_once)
pub struct Free;

impl Operation for Free {
    type Args = (Va,);
    type State<'a> = State<'a>;
    type Ask = Heap;
    type Next = Waiting;

    fn start(state: State<'_>, (block,): Self::Args) -> Result<Step<Heap, Waiting>, Halt> {
        if block.get() == 0 {
            return Ok(Step::Done(answer(Status::Ok)));
        }
        if !state.blocks.contains(&block.get()) {
            return Err(Halt::Refused(GdiplusCase::UnknownBlock.into()));
        }
        Ok(Step::Ask(Heap::Free(block.get()), Waiting::Freed(block.get())))
    }

    fn resume(state: State<'_>, next: Waiting, reply: Heaped) -> Result<Step<Heap, Waiting>, Halt> {
        match (next, reply) {
            (Waiting::Freed(block), Heaped::Freed(true)) => {
                state.blocks.remove(&block);
                Ok(Step::Done(answer(Status::Ok)))
            }
            (Waiting::Taken | Waiting::Freed(_), _) => Err(mismatched()),
        }
    }
}
