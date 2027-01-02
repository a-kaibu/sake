//! ヒープの関数の入口。ハンドルと旗を確かめ、ヒープの錠の順番を頼んでから、ヒープの処理をする。

use core::marker::PhantomData;

use sake_mem::guest::Va;
use sake_save::Save;
use sake_winapi::args::{Flags, HeapHandle};
use sake_winapi::portable::{ByteSize, PortableArgs};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use super::calls::{Created, Reallocated};
use super::{Arena, PROCESS_HEAP, Target};

/// ヒープの覚えへの一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum ArenaOp {
    /// ハンドルと旗を確かめるだけ。
    Check,
    /// `HeapAlloc` の大きさ。
    Alloc(u32),
    /// `HeapReAlloc`。
    ReAlloc {
        /// `lpMem`。
        block: u32,
        /// `dwBytes`。
        size: u32,
    },
    /// `HeapSize` のブロック。
    Size(u32),
    /// `HeapFree` のブロック。
    Free(u32),
    /// `HeapValidate` のブロック。
    Validate(u32),
    /// `HeapCompact`。
    Compact,
    /// `HeapCreate`。
    Create {
        /// `flOptions`。
        options: u32,
        /// `dwInitialSize`。
        initial: u32,
        /// `dwMaximumSize`。
        maximum: u32,
    },
    /// `HeapWalk` の項目の番地。
    Walk(u32),
    /// `HeapDestroy` の、領域を返す所。
    Destroy,
    /// 低断片化にする。
    Fragment,
    /// HeapCompatibilityInformation の値。
    Compatibility,
}

impl Arena<'_> {
    /// `target` のヒープに `op` をする。
    ///
    /// # Errors
    /// 一手ごとの拒むもの。
    ///
    /// # 契約
    /// - 後: `Check` はハンドルと旗を確かめて 0。他は同じ名前の関数の答え @test(the_checks_refuse_the_same_handles_as_the_calls)
    pub fn perform(&mut self, target @ Target { heap, flags: _ }: Target, op: ArenaOp) -> Result<Answer, Halt> {
        match op {
            ArenaOp::Check => self.heaps.which(target).map(|_| Answer::new(0)),
            ArenaOp::Alloc(size) => self.heap_alloc(target, size),
            ArenaOp::ReAlloc { block, size } => self.heap_re_alloc(target, Reallocated { block, size }),
            ArenaOp::Size(block) => self.heap_size(target, block),
            ArenaOp::Free(block) => self.heap_free(target, block),
            ArenaOp::Validate(block) => self.heap_validate(target, block),
            ArenaOp::Compact => self.heap_compact(target),
            ArenaOp::Create { options, initial, maximum } => self.heap_create(Created { options, initial, maximum }),
            ArenaOp::Walk(entry) => self.heap_walk(heap, Va::new(entry)),
            ArenaOp::Destroy => self.heap_destroy(heap),
            ArenaOp::Fragment => self.heaps.fragment(target).map(|able| Answer::new(u32::from(able))),
            ArenaOp::Compatibility => self.heaps.compatibility(target).map(Answer::new),
        }
    }
}

/// ヒープの関数の触る所。
pub trait HeapSeat {
    /// ヒープの覚えに [`Arena::perform`] をする。
    ///
    /// # Errors
    /// 扱わない使い方と内部の障害。
    fn arena(&mut self, target: Target, op: ArenaOp) -> Result<Answer, Halt>;

    /// 呼んだスレッドがヒープ `heap` の錠に一つ入る。
    ///
    /// # Errors
    /// 深さがあふれた。
    fn enter(&mut self, heap: u32) -> Result<(), Halt>;

    /// 呼んだスレッドがヒープ `heap` の錠から一つ出て、空けば待つスレッドを起こす。
    ///
    /// # Errors
    /// 持っていない錠と、内部の障害。
    fn leave(&mut self, heap: u32) -> Result<(), Halt>;

    /// 壊すヒープ `heap` の錠を捨てる。
    ///
    /// # Errors
    /// 他のスレッドが持つか待つ錠は扱わない使い方。
    fn forget(&mut self, heap: u32) -> Result<(), Halt>;
}

/// 呼んだスレッドがヒープ `0` を使える順番を待つ頼み。他のスレッドが錠を持てば、空いてから呼び出しを初めからやり直す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeapTurn(pub Target);

impl Ask for HeapTurn {
    type Reply = ();
}

/// 順番の後にする一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Deed {
    /// 覚えへの一手。
    Arena(ArenaOp),
    /// 錠に入る (`HeapLock`)。
    Lock,
}

/// 順番の後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Turned {
    heap: u32,
    flags: u32,
    deed: Deed,
}

/// 錠の順番を待つ関数。引数から、ヒープと旗と一手を決める。
pub trait Serialized {
    /// 引数の組。
    type Args: PortableArgs;

    /// 順番を待つヒープと旗と、その後の一手。
    fn planned(args: Self::Args) -> (Target, Deed);
}

/// 関数 `F` の呼び出し。
pub struct InTurn<F>(PhantomData<F>);

impl<F: Serialized> Operation for InTurn<F> {
    type Args = F::Args;
    type State<'a> = &'a mut dyn HeapSeat;
    type Ask = HeapTurn;
    type Next = Turned;

    /// # 契約
    /// - 拒む: ヒープでないハンドルと測っていない旗 ([`super::Heaps::which`])
    /// - 後: ハンドルを確かめてから順番を頼む。ヒープは変えない @test(the_turn_is_asked_before_any_change)
    fn start(seat: &mut dyn HeapSeat, args: F::Args) -> Result<Step<HeapTurn, Turned>, Halt> {
        let (target @ Target { heap, flags }, deed) = F::planned(args);
        // HeapCompact の旗はヒープの旗ではないので、ハンドルだけを確かめる。
        let checked = if deed == Deed::Arena(ArenaOp::Compact) { Target { heap, flags: 0 } } else { target };
        seat.arena(checked, ArenaOp::Check)?;
        Ok(Step::Ask(HeapTurn(target), Turned { heap, flags, deed }))
    }

    /// # 契約
    /// - 後: 覚えへの一手の答え。`HeapLock` は錠に入って TRUE @test(a_lock_is_entered_after_the_turn)
    fn resume(seat: &mut dyn HeapSeat, Turned { heap, flags, deed }: Turned, (): ()) -> Result<Step<HeapTurn, Turned>, Halt> {
        let answer = match deed {
            Deed::Arena(op) => seat.arena(Target { heap, flags }, op)?,
            Deed::Lock => {
                seat.enter(heap)?;
                Answer::new(TRUE)
            }
        };
        Ok(Step::Done(answer))
    }
}

/// `HeapAlloc`。
pub struct HeapAlloc;

impl Serialized for HeapAlloc {
    type Args = (HeapHandle, Flags, ByteSize);

    fn planned((heap, flags, size): Self::Args) -> (Target, Deed) {
        (Target { heap: heap.0, flags: flags.0 }, Deed::Arena(ArenaOp::Alloc(size.0)))
    }
}

/// `HeapReAlloc`。
pub struct HeapReAlloc;

impl Serialized for HeapReAlloc {
    type Args = (HeapHandle, Flags, Va, ByteSize);

    fn planned((heap, flags, block, size): Self::Args) -> (Target, Deed) {
        (Target { heap: heap.0, flags: flags.0 }, Deed::Arena(ArenaOp::ReAlloc { block: block.get(), size: size.0 }))
    }
}

/// `HeapFree`。
pub struct HeapFree;

impl Serialized for HeapFree {
    type Args = (HeapHandle, Flags, Va);

    fn planned((heap, flags, block): Self::Args) -> (Target, Deed) {
        (Target { heap: heap.0, flags: flags.0 }, Deed::Arena(ArenaOp::Free(block.get())))
    }
}

/// `HeapValidate`。
pub struct HeapValidate;

impl Serialized for HeapValidate {
    type Args = (HeapHandle, Flags, Va);

    fn planned((heap, flags, block): Self::Args) -> (Target, Deed) {
        (Target { heap: heap.0, flags: flags.0 }, Deed::Arena(ArenaOp::Validate(block.get())))
    }
}

/// `HeapCompact`。
pub struct HeapCompact;

impl Serialized for HeapCompact {
    type Args = (HeapHandle, Flags);

    fn planned((heap, flags): Self::Args) -> (Target, Deed) {
        (Target { heap: heap.0, flags: flags.0 }, Deed::Arena(ArenaOp::Compact))
    }
}

/// `HeapLock`。
pub struct HeapLock;

impl Serialized for HeapLock {
    type Args = (HeapHandle,);

    fn planned((heap,): Self::Args) -> (Target, Deed) {
        (Target { heap: heap.0, flags: 0 }, Deed::Lock)
    }
}

/// `GetProcessHeap()`。
///
/// # 契約
/// - 後: プロセスのヒープのハンドル @test(the_process_heap_is_answered)
///
/// # Errors
/// 止まらない。
pub fn get_process_heap(_: &mut dyn HeapSeat, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(PROCESS_HEAP))
}

/// `HeapSize(heap, flags, block)`。錠は待たない。
///
/// # Errors
/// [`Arena::perform`] の拒むもの。
pub fn heap_size(seat: &mut dyn HeapSeat, (heap, flags, block): (HeapHandle, Flags, Va)) -> Result<Answer, Halt> {
    seat.arena(Target { heap: heap.0, flags: flags.0 }, ArenaOp::Size(block.get()))
}

/// `HeapCreate(options, initial, maximum)`。
///
/// # Errors
/// [`Arena::perform`] の拒むもの。
pub fn heap_create(seat: &mut dyn HeapSeat, (options, initial, maximum): (Flags, ByteSize, ByteSize)) -> Result<Answer, Halt> {
    seat.arena(Target { heap: PROCESS_HEAP, flags: 0 }, ArenaOp::Create { options: options.0, initial: initial.0, maximum: maximum.0 })
}

/// `HeapDestroy(heap)`。
///
/// # Errors
/// [`Arena::perform`] の拒むもの。
pub fn heap_destroy(seat: &mut dyn HeapSeat, (heap,): (HeapHandle,)) -> Result<Answer, Halt> {
    seat.forget(heap.0)?;
    seat.arena(Target { heap: heap.0, flags: 0 }, ArenaOp::Destroy)
}

/// `HeapUnlock(heap)`。
///
/// # Errors
/// [`Arena::perform`] の拒むもの。
pub fn heap_unlock(seat: &mut dyn HeapSeat, (heap,): (HeapHandle,)) -> Result<Answer, Halt> {
    seat.arena(Target { heap: heap.0, flags: 0 }, ArenaOp::Check)?;
    seat.leave(heap.0)?;
    Ok(Answer::new(TRUE))
}

/// `HeapWalk(heap, entry)`。錠は待たない。
///
/// # Errors
/// [`Arena::perform`] の拒むもの。
pub fn heap_walk(seat: &mut dyn HeapSeat, (heap, entry): (HeapHandle, Va)) -> Result<Answer, Halt> {
    seat.arena(Target { heap: heap.0, flags: 0 }, ArenaOp::Walk(entry.get()))
}
