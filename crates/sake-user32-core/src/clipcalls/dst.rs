//! クリップボードの操作の決定的な模擬試験 (DST)。任意の順の操作に、送った手続きの中からの操作 (再入) と Global の確保の失敗を混ぜ、
//! 頼みに答える側が壊れないことを確かめる: 解放するのは生きているブロックだけで二度解放しない。操作の後でクリップボードの指す手は
//! 全て生きている。

use proptest::prelude::*;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::args::{ClipboardFormat, Handle, Hwnd};
use sake_winapi::step::{Halt, Operation, Step};

use super::chain::{ChangeClipboardChain, CloseClipboard, EmptyClipboard, SetClipboardViewer};
use super::data::{GetClipboardData, SetClipboardData};
use super::{Block, Clip, ClipAsk, ClipReply};
use crate::clipboard::{Board, Data, Format, Process};
use crate::testing::{guest_of, memory_at, no_strays, thread_of, windows_of};
use crate::windows::Windows;

const WINDOWS: [Hwnd; 2] = [Hwnd(2), Hwnd(4)];
/// ブロックの中身を置く番地 (手の値に足す)。
const BASE: u32 = 0x10_0000;

/// 一つの操作。
#[derive(Clone, Copy, Debug)]
enum Op {
    Open,
    Close,
    Empty,
    SetNew(u32),
    SetDelayed(u32),
    SetSame(u32),
    Get(u32),
    View(usize),
    Leave(usize),
}

fn operations() -> impl Strategy<Value = Op> {
    let format = prop_oneof![Just(1_u32), Just(7), Just(13), Just(16), Just(0xC000)];
    prop_oneof![
        Just(Op::Open),
        Just(Op::Close),
        Just(Op::Empty),
        format.clone().prop_map(Op::SetNew),
        format.clone().prop_map(Op::SetDelayed),
        format.clone().prop_map(Op::SetSame),
        format.prop_map(Op::Get),
        (0_usize..2).prop_map(Op::View),
        (0_usize..2).prop_map(Op::Leave),
    ]
}

/// 模擬の世界。
struct World {
    board: Board<kome::ThreadId, Hwnd>,
    windows: Windows,
    memory: BTreeMap<u32, u8>,
    live: BTreeSet<u32>,
    next: u32,
    /// 手続きの中で行う操作。
    nested: Vec<Op>,
    /// 確保が失敗する回。
    failing: Vec<bool>,
    depth: u8,
}

impl World {
    fn clip(&mut self) -> Clip<'_> {
        Clip { board: &mut self.board, windows: &self.windows, strays: no_strays(), thread: thread_of(1), process: Process(1), machine: sake_kernel32_core::codepage::CodePage::Western, guest: guest_of(&mut self.memory) }
    }

    /// 中身が "ab\0\0" の新しいブロック。
    fn allocate(&mut self) -> u32 {
        self.next = self.next.saturating_add(0x10);
        let handle = self.next;
        self.live.insert(handle);
        for (byte, at) in [b'a', b'b', 0, 0].iter().zip(BASE.saturating_add(handle)..) {
            self.memory.insert(at, *byte);
        }
        handle
    }

    fn bytes(&self, handle: u32) -> Vec<u8> {
        (BASE.saturating_add(handle)..).take(4).filter_map(|at| self.memory.get(&at).copied()).collect()
    }

    fn answer(&mut self, ask: ClipAsk) -> Result<ClipReply, TestCaseError> {
        Ok(match ask {
            ClipAsk::Send { .. } => {
                if self.depth < 2 && let Some(op) = self.nested.pop() {
                    self.depth = self.depth.saturating_add(1);
                    self.perform(op)?;
                    self.depth = self.depth.saturating_sub(1);
                }
                ClipReply::Value(1)
            }
            ClipAsk::Post(_) => ClipReply::Done,
            ClipAsk::Free { handle } => {
                prop_assert!(self.live.remove(&handle), "生きていないブロックの解放 {handle:#x}");
                ClipReply::Done
            }
            ClipAsk::Read { handle } => {
                prop_assert!(self.live.contains(&handle), "生きていないブロックを読む {handle:#x}");
                ClipReply::Block(Block { at: BASE.saturating_add(handle), bytes: self.bytes(handle) })
            }
            ClipAsk::Moveable { .. } => ClipReply::Moveable(true),
            ClipAsk::Make { .. } => {
                if self.failing.pop() == Some(true) { ClipReply::Made(None) } else { ClipReply::Made(Some(self.allocate())) }
            }
        })
    }

    /// 操作を終わりか拒みまで進め、答えの値を返す。
    fn drive<O>(&mut self, args: O::Args) -> Result<Option<u32>, TestCaseError>
    where
        O: for<'a> Operation<State<'a> = Clip<'a>, Ask = ClipAsk>,
    {
        let mut step = O::start(self.clip(), args);
        for _ in 0..64 {
            match step {
                Ok(Step::Done(answer)) => return Ok(Some(answer.value)),
                Ok(Step::Ask(ask, next)) => {
                    let reply = self.answer(ask)?;
                    step = O::resume(self.clip(), next, reply);
                }
                Err(Halt::Refused(_)) => return Ok(None),
                Err(other @ (Halt::Fault(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => return Err(TestCaseError::fail(format!("壊れた止まり方 {other:?}"))),
            }
        }
        Err(TestCaseError::fail("終わらない"))
    }

    fn perform(&mut self, op: Op) -> Result<(), TestCaseError> {
        match op {
            Op::Open => {
                self.board.open(thread_of(1), Some(WINDOWS[0]));
            }
            Op::Close => {
                self.drive::<CloseClipboard>(())?;
            }
            Op::Empty => {
                self.drive::<EmptyClipboard>(())?;
            }
            Op::SetNew(format) => {
                let handle = self.allocate();
                let set = self.drive::<SetClipboardData>((ClipboardFormat(format), Handle(handle)))?;
                if set != Some(handle) {
                    self.live.remove(&handle);
                }
            }
            Op::SetDelayed(format) => {
                self.drive::<SetClipboardData>((ClipboardFormat(format), Handle(0)))?;
            }
            Op::SetSame(format) => {
                let held = self.board.data(Format(format)).and_then(|data| match data {
                    Data::Placed(block) => block.within(Process(1)),
                    Data::Delayed | Data::Made => None,
                });
                if let Some(handle) = held {
                    self.drive::<SetClipboardData>((ClipboardFormat(13), Handle(handle)))?;
                }
            }
            Op::Get(format) => {
                if let Some(handle) = self.drive::<GetClipboardData>((ClipboardFormat(format),))? {
                    prop_assert!(handle == 0 || self.live.contains(&handle), "死んだブロックを返した {handle:#x}");
                }
            }
            Op::View(window) => {
                self.drive::<SetClipboardViewer>((WINDOWS[window],))?;
            }
            Op::Leave(window) => {
                self.drive::<ChangeClipboardChain>((WINDOWS[window], Hwnd(0)))?;
            }
        }
        Ok(())
    }

    /// クリップボードの指すブロックは全て生きている。
    fn dangling(&self) -> Option<u32> {
        [1, 7, 13, 16, 0xC000].into_iter().filter_map(|format| self.board.data(Format(format))).find_map(|data| match data {
            Data::Placed(block) => block.within(Process(1)).filter(|handle| !self.live.contains(handle)),
            Data::Delayed | Data::Made => None,
        })
    }
}

proptest! {
    #[test]
    fn no_block_is_freed_twice_or_left_dangling(
        ops in proptest::collection::vec(operations(), 1..40),
        nested in proptest::collection::vec(operations(), 0..8),
        failing in proptest::collection::vec(any::<bool>(), 0..8),
    ) {
        let windows = windows_of(&[(WINDOWS[0], 1), (WINDOWS[1], 1)]);
        let mut world = World { board: Board::default(), windows, memory: memory_at(BASE, &[]), live: BTreeSet::new(), next: 0x100, nested, failing, depth: 0 };
        for op in ops {
            world.perform(op)?;
            prop_assert_eq!(world.dangling(), None, "操作 {:?} の後", op);
        }
    }
}
