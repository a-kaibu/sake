//! HGLOBAL の上の流れの関数が外へ頼むこと。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::step::{Ask, Halt};

/// 流れの関数の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// Global のブロックの手の、今の中身の場所。
    Contents(u32),
    /// 空の動かせるブロック (`GlobalAlloc(GMEM_MOVEABLE | GMEM_DDESHARE, 0)`)。
    Empty,
    /// ブロックを `bytes` バイトにする (伸びた所は 0)。
    Resize {
        /// ブロックの手。
        memory: u32,
        /// 新しいバイト数。
        bytes: u32,
    },
    /// ブロックを解放する。
    Free(u32),
    /// ole32 の流れの IStream のオブジェクトを一つ作る。
    Open,
    /// この番地のオブジェクトの区画を空ける。
    Close(u32),
}

/// ブロックの今の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// ゲストの番地。
    pub start: u32,
    /// ブロックの大きさ。
    pub size: u32,
    /// 鍵を外すと最後のエラーが 0 になるか。
    pub resets_error: bool,
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Got {
    /// ブロックの中身の場所。
    Held(Held),
    /// ブロックの手かオブジェクトの番地。
    Handle(u32),
    /// 済んだ。
    Done,
}

impl Ask for Want {
    type Reply = Got;
}

/// 頼んだものと違う答え。
const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("流れの頼みと違う答えが届いた"))
}

impl Got {
    /// 中身の場所の答え。
    pub(super) const fn held(self) -> Result<Held, Halt> {
        match self {
            Self::Held(held) => Ok(held),
            Self::Handle(_) | Self::Done => Err(mismatched()),
        }
    }

    /// 手か番地の答え。
    pub(super) const fn handle(self) -> Result<u32, Halt> {
        match self {
            Self::Handle(handle) => Ok(handle),
            Self::Held(_) | Self::Done => Err(mismatched()),
        }
    }

    /// 済んだという答え。
    pub(super) const fn done(self) -> Result<(), Halt> {
        match self {
            Self::Done => Ok(()),
            Self::Held(_) | Self::Handle(_) => Err(mismatched()),
        }
    }
}
