//! 手を変えない問い合わせ (`GlobalHandle`・`GlobalSize`・`GlobalFlags` と、他の関数が中身を読む口)。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Blocks, Contents};
use crate::memory::heaps::broken;
use crate::memory::moveable::{Block, Family};

impl Blocks<'_> {
    /// `GlobalHandle`・`LocalHandle`。
    ///
    /// # Errors
    /// ブロックでない番地は扱わない使い方。
    pub fn handle_of(&self, pointer: u32) -> Result<Answer, Halt> {
        if pointer == 0 {
            return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
        }
        if let Some(handle) = self.globals.owner(pointer) {
            return Ok(Answer::new(handle));
        }
        match self.target(pointer)? {
            Block::Fixed | Block::Moveable(_) => Ok(Answer::new(pointer)),
        }
    }

    /// 手 `handle` の中身。
    ///
    /// # Errors
    /// ブロックでない手は扱わない使い方。
    pub fn contents(&self, handle: u32) -> Result<Contents, Halt> {
        match self.target(handle)? {
            Block::Moveable(block) => Ok(Contents { at: block.data.absent(Absent::Omitted, 0), size: block.size, resets_error: block.locks == 0 }),
            Block::Fixed => {
                let size = self.fixed_size(handle).ok_or(broken("固定のブロックの大きさ"))?;
                Ok(Contents { at: handle, size, resets_error: false })
            }
        }
    }

    /// 手 `handle` が動かせるブロックか。
    ///
    /// # Errors
    /// ブロックでない手は扱わない使い方。
    pub fn is_moveable(&self, handle: u32) -> Result<bool, Halt> {
        match self.target(handle)? {
            Block::Fixed => Ok(false),
            Block::Moveable(_) => Ok(true),
        }
    }

    /// `GlobalSize`・`LocalSize`。
    ///
    /// # Errors
    /// ブロックでない手は扱わない使い方。
    pub fn size(&self, handle: u32) -> Result<Answer, Halt> {
        Ok(Answer::new(self.contents(handle)?.size))
    }

    /// `GlobalFlags`・`LocalFlags`。
    ///
    /// # Errors
    /// ブロックでない手は扱わない使い方。
    pub fn flags(&self, family: Family, handle: u32) -> Result<Answer, Halt> {
        match self.target(handle)? {
            Block::Fixed => Ok(Answer::new(0)),
            Block::Moveable(block) => Ok(Answer::new(block.flags(family))),
        }
    }
}
