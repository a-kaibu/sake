//! 流れの関数が外へ頼むこと。

use sake_core::end::Broken;
use sake_winapi::error::WinError;
use sake_winapi::step::{Ask, Halt};

use crate::heap::Heap;

/// 流れの関数の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// プロセスのヒープへの頼み。
    Heap(Heap),
    /// SHCreateMemStream の流れの IStream のオブジェクトを一つ作る。
    Open,
    /// この番地のオブジェクトの区画を空ける。
    Close(u32),
    /// 流れを作るときの DLL の遅延読み込み。
    LoadStreams,
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Got {
    /// ヒープのブロックかオブジェクトの番地 (作れなければ `None`)。空けるのも `Some`。
    Address(Option<u32>),
    /// 読み込みの初期化が残す最後のエラー。
    Loaded(Option<WinError>),
}

impl Ask for Want {
    type Reply = Got;
}

impl Got {
    /// 番地の答え。
    pub(super) const fn address(self) -> Result<Option<u32>, Halt> {
        match self {
            Self::Address(address) => Ok(address),
            Self::Loaded(_) => Err(Halt::Broken(Broken::State("番地を頼んだのに、読み込みの答えが届いた"))),
        }
    }

    /// 読み込みの答え。
    pub(super) const fn loaded(self) -> Result<Option<WinError>, Halt> {
        match self {
            Self::Loaded(error) => Ok(error),
            Self::Address(_) => Err(Halt::Broken(Broken::State("読み込みを頼んだのに、番地の答えが届いた"))),
        }
    }
}
