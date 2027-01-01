//! Global と Local のメモリの関数の入口。確保・伸縮・大きさ・解放は、プロセスのヒープの錠の順番を頼んでからする。

use core::marker::PhantomData;

use sake_mem::guest::Va;
use sake_save::Save;
use sake_winapi::args::{DataLength, Flags, Hglobal};
use sake_winapi::portable::{ByteSize, PortableArgs};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Blocks;
use crate::memory::heaps::entry::HeapTurn;
use crate::memory::heaps::{PROCESS_HEAP, Target};
use crate::memory::moveable::{Asked, Family};

/// 手とブロックへの一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum BlockOp {
    /// `GlobalAlloc`。
    Alloc {
        /// `uFlags`。
        flags: u32,
        /// `dwBytes`。
        bytes: u32,
    },
    /// `GlobalReAlloc`。
    ReAlloc {
        /// `hMem`。
        handle: u32,
        /// `uFlags`。
        flags: u32,
        /// `dwBytes`。
        bytes: u32,
    },
    /// `GlobalLock` の手。
    Lock(u32),
    /// `GlobalUnlock` の手。
    Unlock(u32),
    /// `GlobalHandle` の番地。
    HandleOf(u32),
    /// `GlobalSize` の手。
    Size(u32),
    /// `GlobalFlags` の手。
    Flags(u32),
    /// `GlobalFree` の手。
    Free(u32),
}

impl Blocks<'_> {
    /// `family` の組の関数として `op` をする。
    ///
    /// # Errors
    /// 一手ごとの拒むもの。
    ///
    /// # 契約
    /// - 後: 同じ名前の関数の答え @test(each_call_answers_as_its_step)
    pub fn perform(&mut self, family: Family, op: BlockOp) -> Result<Answer, Halt> {
        match op {
            BlockOp::Alloc { flags, bytes } => self.alloc(family, Asked { flags, bytes }),
            BlockOp::ReAlloc { handle, flags, bytes } => self.re_alloc(family, handle, Asked { flags, bytes }),
            BlockOp::Lock(handle) => self.lock(handle),
            BlockOp::Unlock(handle) => self.unlock(family, handle),
            BlockOp::HandleOf(pointer) => self.handle_of(pointer),
            BlockOp::Size(handle) => self.size(handle),
            BlockOp::Flags(handle) => self.flags(family, handle),
            BlockOp::Free(handle) => self.free(handle),
        }
    }
}

/// Global と Local の関数の触る所。
pub trait BlockSeat {
    /// 手の覚えとプロセスのヒープに [`Blocks::perform`] をする。
    ///
    /// # Errors
    /// 扱わない使い方と内部の障害。
    fn blocks(&mut self, family: Family, op: BlockOp) -> Result<Answer, Halt>;
}

/// 関数の組。
pub trait Group {
    /// この組。
    const FAMILY: Family;
}

/// `Global…` の組。
pub struct Global;

impl Group for Global {
    const FAMILY: Family = Family::Global;
}

/// `Local…` の組。
pub struct Local;

impl Group for Local {
    const FAMILY: Family = Family::Local;
}

/// プロセスのヒープの順番を待つ関数。
pub trait Queued {
    /// 引数の組。
    type Args: PortableArgs;

    /// 順番の後の一手。
    fn planned(args: Self::Args) -> BlockOp;
}

/// `G` の組の関数 `F` の呼び出し。
pub struct InProcessTurn<G, F>(PhantomData<(G, F)>);

impl<G: Group, F: Queued> Operation for InProcessTurn<G, F> {
    type Args = F::Args;
    type State<'a> = &'a mut dyn BlockSeat;
    type Ask = HeapTurn;
    type Next = BlockOp;

    /// # 契約
    /// - 後: プロセスのヒープの順番を頼む。ブロックは変えない @test(each_call_answers_as_its_step)
    fn start(_: &mut dyn BlockSeat, args: F::Args) -> Result<Step<HeapTurn, BlockOp>, Halt> {
        Ok(Step::Ask(HeapTurn(Target { heap: PROCESS_HEAP, flags: 0 }), F::planned(args)))
    }

    fn resume(seat: &mut dyn BlockSeat, op: BlockOp, (): ()) -> Result<Step<HeapTurn, BlockOp>, Halt> {
        seat.blocks(G::FAMILY, op).map(Step::Done)
    }
}

/// `GlobalAlloc`・`LocalAlloc`。
pub struct Allocate;

impl Queued for Allocate {
    type Args = (Flags, ByteSize);

    fn planned((flags, bytes): Self::Args) -> BlockOp {
        BlockOp::Alloc { flags: flags.0, bytes: bytes.0 }
    }
}

/// `GlobalReAlloc`・`LocalReAlloc`。
pub struct Reallocate;

impl Queued for Reallocate {
    type Args = (Hglobal, DataLength, Flags);

    fn planned((handle, bytes, flags): Self::Args) -> BlockOp {
        BlockOp::ReAlloc { handle: handle.0, flags: flags.0, bytes: bytes.0 }
    }
}

/// `GlobalSize`・`LocalSize`。
pub struct Measure;

impl Queued for Measure {
    type Args = (Hglobal,);

    fn planned((handle,): Self::Args) -> BlockOp {
        BlockOp::Size(handle.0)
    }
}

/// `GlobalFree`・`LocalFree`。
pub struct Release;

impl Queued for Release {
    type Args = (Hglobal,);

    fn planned((handle,): Self::Args) -> BlockOp {
        BlockOp::Free(handle.0)
    }
}

/// `GlobalLock`・`LocalLock`。錠は待たない。
///
/// # Errors
/// [`Blocks::perform`] の拒むもの。
pub fn lock<G: Group>(seat: &mut dyn BlockSeat, (handle,): (Hglobal,)) -> Result<Answer, Halt> {
    seat.blocks(G::FAMILY, BlockOp::Lock(handle.0))
}

/// `GlobalUnlock`・`LocalUnlock`。錠は待たない。
///
/// # Errors
/// [`Blocks::perform`] の拒むもの。
pub fn unlock<G: Group>(seat: &mut dyn BlockSeat, (handle,): (Hglobal,)) -> Result<Answer, Halt> {
    seat.blocks(G::FAMILY, BlockOp::Unlock(handle.0))
}

/// `GlobalHandle`・`LocalHandle`。錠は待たない。
///
/// # Errors
/// [`Blocks::perform`] の拒むもの。
pub fn handle_of<G: Group>(seat: &mut dyn BlockSeat, (pointer,): (Va,)) -> Result<Answer, Halt> {
    seat.blocks(G::FAMILY, BlockOp::HandleOf(pointer.get()))
}

/// `GlobalFlags`・`LocalFlags`。錠は待たない。
///
/// # Errors
/// [`Blocks::perform`] の拒むもの。
pub fn flags<G: Group>(seat: &mut dyn BlockSeat, (handle,): (Hglobal,)) -> Result<Answer, Halt> {
    seat.blocks(G::FAMILY, BlockOp::Flags(handle.0))
}
