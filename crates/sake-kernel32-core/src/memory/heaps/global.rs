//! Global と Local のメモリ (kernel32 の `GlobalAlloc`・`GlobalReAlloc`・`GlobalLock`・`GlobalUnlock`・
//! `GlobalHandle`・`GlobalSize`・`GlobalFlags`・`GlobalFree` と、Local の同じ組)。
//!
//! 固定のブロックはプロセスのヒープのブロックそのもので、指し先が手。動かせるブロックは、ヒープに置いた
//! 8 バイトの項目 {旗, 中身の指し先} の 2 語目のアドレスを手にする (手は 8 で割って 4 余る。手から中身の
//! 指し先を読むゲストがいる)。項目の旗の語は Windows 実機と同じ並び (guest/globalmem.golden の *.entry):
//! 使用中 1、動かせる 2、捨てられる 4、捨てた 8、DDE の共有 0x8000、ビット 16 から鍵の数 (8 ビット)。
//! 覚えはホストの側が元で、変えるたびに項目へ書き写す。
//!
//! Global と Local の違いは、捨てられる印の値 (GMEM_DISCARDABLE 0x100、LMEM_DISCARDABLE 0xF00)、DDE の
//! 共有の印 (Global だけ)、固定のブロックの鍵外し (Global は TRUE、Local は FALSE と ERROR_NOT_LOCKED)。
//! 確保と解放がヒープの錠を待つのは呼ぶ側が先に済ませる。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::arena::Resizing;
use super::{Arena, Which, broken};
use crate::cases::Kernel32Case;
use crate::memory::globals::Globals;
use crate::memory::moveable::{Alloc, AllocRefused, Asked, Block, Family, Moveable, Resize, ResizeRefused};

pub mod entry;
mod query;

const ERROR_DISCARDED: WinError = WinError::code::<157>();
const ERROR_NOT_LOCKED: WinError = WinError::code::<158>();
/// 動かせるブロックの項目の大きさ。
const ENTRY: u32 = 8;

/// 手の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contents {
    /// 中身の先頭 (捨てていれば 0)。
    pub at: u32,
    /// 頼まれた大きさ。
    pub size: u32,
    /// 鍵の無い動かせるブロックか (中身を読む関数が最後のエラーを消す)。
    pub resets_error: bool,
}

/// 動かせるブロックの表と、プロセスのヒープを借りた一手。
pub struct Blocks<'a> {
    /// 動かせるブロックの覚え。
    pub globals: &'a mut Globals,
    /// ヒープと、プロセスの口。
    pub arena: Arena<'a>,
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

const fn out_of_memory() -> Answer {
    Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0)
}

/// 取れた番地の答え。取れなければ 0 と `ERROR_NOT_ENOUGH_MEMORY`。
const fn placed(at: Option<u32>) -> Answer {
    match at {
        Some(at) => Answer::new(at),
        None => out_of_memory(),
    }
}

impl Blocks<'_> {
    /// 手 `handle` の指すもの。
    ///
    /// # Errors
    /// 動かせるブロックの中身の指し先か、ブロックでない値は扱わない使い方。
    fn target(&self, handle: u32) -> Result<Block, Halt> {
        if let Some(found) = self.globals.block(handle) {
            return Ok(Block::Moveable(found));
        }
        if self.globals.owner(handle).is_some() {
            return Err(refused(Kernel32Case::MoveablePointerAsHandle));
        }
        match self.fixed_size(handle) {
            Some(_) => Ok(Block::Fixed),
            None => Err(refused(Kernel32Case::NotGlobalBlock)),
        }
    }

    fn fixed_size(&self, start: u32) -> Option<u32> {
        self.arena.heaps.size(Which::Process, start)
    }

    fn take(&mut self, size: u32, zeroed: bool) -> Result<Option<u32>, Halt> {
        self.arena.alloc(Which::Process, size, zeroed)
    }

    fn give_back(&mut self, start: u32, what: &'static str) -> Result<(), Halt> {
        if self.arena.free(Which::Process, start)? { Ok(()) } else { Err(broken(what)) }
    }

    fn store(&mut self, handle: u32, block: Moveable) -> Result<(), Halt> {
        self.globals.put(handle, block);
        let entry = handle.wrapping_sub(4);
        let data = block.data.absent(Absent::Omitted, 0);
        let mut guest = self.arena.guest();
        guest
            .write(Va::new(entry), &block.entry().to_le_bytes())
            .and_then(|()| guest.write(Va::new(handle), &data.to_le_bytes()))
            .map_err(|_| broken("動かせるブロックの項目へ書けない"))
    }

    /// `GlobalAlloc`・`LocalAlloc`。
    ///
    /// # Errors
    /// 測っていない旗は扱わない使い方。
    ///
    /// # 契約
    /// - 後: 取れなければ 0 と `ERROR_NOT_ENOUGH_MEMORY` で、何も残さない @test(sake::guests globalmem::the_default_host_matches_windows) @test(handles_keep_their_contents_and_locks)
    pub fn alloc(&mut self, family: Family, asked @ Asked { flags: _, bytes }: Asked) -> Result<Answer, Halt> {
        let plan = family.alloc(asked).map_err(|why| {
            refused(match why {
                AllocRefused::OtherFlags => Kernel32Case::OtherAllocFlags,
                AllocRefused::FixedDiscardableOrShared => Kernel32Case::FixedBlockDiscardableOrDdeShare,
            })
        })?;
        let (zeroed, discardable, shared) = match plan {
            Alloc::Fixed { size, zeroed } => return Ok(placed(self.take(size, zeroed)?)),
            Alloc::Moveable { zeroed, discardable, shared } => (zeroed, discardable, shared),
        };
        let Some(entry) = self.take(ENTRY, false)? else { return Ok(out_of_memory()) };
        let data = if bytes == 0 {
            None
        } else if let Some(data) = self.take(bytes, zeroed)? {
            Some(data)
        } else {
            self.give_back(entry, "動かせるブロックの項目")?;
            return Ok(out_of_memory());
        };
        let handle = entry.wrapping_add(4);
        self.store(handle, Moveable { data, size: bytes, locks: 0, discardable, shared })?;
        Ok(Answer::new(handle))
    }

    /// `GlobalReAlloc`・`LocalReAlloc`。
    ///
    /// # Errors
    /// 測っていない旗と手は扱わない使い方。
    ///
    /// # 契約
    /// - 後: [`Family::resize`] の決めた通りにする。取れなければ 0 と `ERROR_NOT_ENOUGH_MEMORY` で、前のブロックは残る @test(sake::guests globalmem::the_default_host_matches_windows) @test(handles_keep_their_contents_and_locks)
    pub fn re_alloc(&mut self, family: Family, handle: u32, asked @ Asked { flags, bytes }: Asked) -> Result<Answer, Halt> {
        if !family.accepts_resize(flags) {
            return Err(refused(Kernel32Case::OtherReallocFlags));
        }
        let block = self.target(handle)?;
        let plan = family.resize(block, asked).map_err(|why| {
            refused(match why {
                ResizeRefused::ModifyFixedToMoveable => Kernel32Case::ModifyFixedToMoveable,
                ResizeRefused::FixedToZero => Kernel32Case::ResizeFixedToZero,
                ResizeRefused::ZeroWithoutMoveable => Kernel32Case::ResizeFixedToZeroWithoutMoveable,
            })
        })?;
        match plan {
            Resize::Keep => Ok(Answer::new(handle)),
            Resize::Fixed { zeroed, may_move } => Ok(placed(self.arena.resize(Which::Process, handle, Resizing { size: bytes, zeroed, may_move })?)),
            Resize::Mark(block) => {
                self.store(handle, block)?;
                Ok(Answer::new(handle))
            }
            // 最後のエラーは変えない (guest/globalmem.golden の moveable.discard_locked)。
            Resize::Locked => Ok(Answer::new(0)),
            Resize::Discard(block) => {
                if let Some(data) = block.data {
                    self.give_back(data, "動かせるブロックの中身")?;
                }
                self.store(handle, Moveable { data: None, size: 0, ..block })?;
                Ok(Answer::new(handle))
            }
            Resize::Data { block, zeroed, may_move } => {
                let moved = match block.data {
                    None => self.take(bytes, zeroed)?,
                    Some(data) => self.arena.resize(Which::Process, data, Resizing { size: bytes, zeroed, may_move })?,
                };
                let Some(data) = moved else { return Ok(out_of_memory()) };
                self.store(handle, Moveable { data: Some(data), size: bytes, ..block })?;
                Ok(Answer::new(handle))
            }
        }
    }

    /// `GlobalLock`・`LocalLock`。
    ///
    /// # Errors
    /// ブロックでない手は扱わない使い方。
    pub fn lock(&mut self, handle: u32) -> Result<Answer, Halt> {
        if handle == 0 {
            return Ok(Answer::new(0));
        }
        match self.target(handle)? {
            Block::Fixed => Ok(Answer::new(handle)),
            Block::Moveable(block) => {
                let Some((block, data)) = block.locked() else { return Ok(Answer::fail(ERROR_DISCARDED, 0)) };
                self.store(handle, block)?;
                Ok(Answer::new(data))
            }
        }
    }

    /// `GlobalUnlock`・`LocalUnlock`。
    ///
    /// # Errors
    /// ブロックでない手は扱わない使い方。
    pub fn unlock(&mut self, family: Family, handle: u32) -> Result<Answer, Halt> {
        match self.target(handle)? {
            Block::Fixed => Ok(match family {
                Family::Global => Answer::new(TRUE),
                Family::Local => Answer::fail(ERROR_NOT_LOCKED, FALSE),
            }),
            Block::Moveable(block) => {
                let Some(block) = block.unlocked() else { return Ok(Answer::fail(ERROR_NOT_LOCKED, FALSE)) };
                self.store(handle, block)?;
                Ok(if block.locks == 0 { Answer::fail(WinError::SUCCESS, FALSE) } else { Answer::new(TRUE) })
            }
        }
    }

    /// `GlobalFree`・`LocalFree`。
    ///
    /// # Errors
    /// ブロックでない手は扱わない使い方。
    ///
    /// # 契約
    /// - 後: 0 を返し、項目と中身はヒープに戻る。手 0 は何もしない @test(handles_keep_their_contents_and_locks)
    pub fn free(&mut self, handle: u32) -> Result<Answer, Halt> {
        if handle == 0 {
            return Ok(Answer::new(0));
        }
        match self.target(handle)? {
            Block::Fixed => self.give_back(handle, "固定のブロック")?,
            Block::Moveable(block) => {
                self.globals.remove(handle);
                if let Some(data) = block.data {
                    self.give_back(data, "動かせるブロックの中身")?;
                }
                self.give_back(handle.wrapping_sub(4), "動かせるブロックの項目")?;
            }
        }
        Ok(Answer::new(0))
    }
}
