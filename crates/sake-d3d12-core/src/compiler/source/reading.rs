//! kernel32 の関数を順に呼んで、ファイルの全体を読む。

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Argument;
use sake_winapi::step::Halt;

use super::{Got, Work, broken};

/// 開けなかったハンドル。
pub(crate) const INVALID_HANDLE: u32 = 0xFFFF_FFFF;
/// ERROR_OUTOFMEMORY。
const OUT_OF_MEMORY: u32 = 14;

/// 開くファイルの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Name {
    /// ANSI の名前。
    Narrow(Vec<u8>),
    /// UTF-16 の名前の番地。
    Wide(u32),
}

/// ファイルを `access` で、`disposition` の決まりで、読む者を許して開く呼び出し。
pub(crate) fn opening(name: Name, access: u32, disposition: u32) -> Work {
    const SHARE_READ: u32 = 1;
    const ATTRIBUTE_NORMAL: u32 = 0x80;
    let (function, name) = match name {
        Name::Narrow(name) => ("CreateFileA", Argument::Block([name.as_slice(), b"\0"].concat())),
        Name::Wide(at) => ("CreateFileW", Argument::Value(at)),
    };
    let rest = [access, SHARE_READ, 0, disposition, ATTRIBUTE_NORMAL, 0].map(Argument::Value);
    Work::Kernel(function, core::iter::once(name).chain(rest).collect())
}

/// ReadFile か WriteFile: ファイル `file` と番地 `at` の間で `size` バイトを移し、移した数を受け取る。
pub(crate) fn transfer(function: &'static str, file: u32, at: u32, size: u32) -> Work {
    let args = vec![Argument::Value(file), Argument::Value(at), Argument::Value(size), Argument::Block(vec![0; 4]), Argument::Value(0)];
    Work::Kernel(function, args)
}

/// ファイルの読み込みの途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) enum Reading {
    /// CreateFile を待つ。
    Open,
    /// 開けなかった最後のエラーを待つ。
    OpenFailed,
    /// GetFileSize を待つ。
    Size {
        /// ファイル。
        file: u32,
    },
    /// 読み込み先のブロックを待つ。
    Alloc {
        /// ファイル。
        file: u32,
        /// ファイルの大きさ。
        size: u32,
    },
    /// ReadFile を待つ。
    Read {
        /// ファイル。
        file: u32,
        /// 読み込み先のブロック。
        at: u32,
    },
    /// 読めなかった最後のエラーを待つ。
    ReadFailed {
        /// ファイル。
        file: u32,
        /// 読み込み先のブロック。
        at: u32,
    },
    /// ブロックを返し終えるのを待つ。
    Freeing {
        /// ファイル。
        file: u32,
        /// 読んだ答え。
        outcome: Result<Vec<u8>, u32>,
    },
    /// CloseHandle を待つ。
    Close(Result<Vec<u8>, u32>),
}

/// 読み込みの次にすること。
#[derive(Clone, Debug)]
pub(crate) enum Progress {
    /// 頼んで、続きの状態で待つ。
    Ask(Work, Reading),
    /// 済んだ。中身か Win32 のエラー。
    Done(Result<Vec<u8>, u32>),
}

/// ファイル `file` を閉じる。読んだ答えは `outcome`。
fn close(file: u32, outcome: Result<Vec<u8>, u32>) -> Progress {
    Progress::Ask(Work::Kernel("CloseHandle", vec![Argument::Value(file)]), Reading::Close(outcome))
}

impl Reading {
    /// ファイル `name` を読み始める。
    pub(crate) fn start(name: Name) -> Progress {
        const READ: u32 = 0x8000_0000;
        const OPEN_EXISTING: u32 = 3;
        Progress::Ask(opening(name, READ, OPEN_EXISTING), Self::Open)
    }

    /// 届いた `got` で進める。失敗は、開いていれば閉じてから最後のエラー。
    pub(crate) fn resume(self, guest: &mut Guest<'_>, got: Got) -> Result<Progress, Halt> {
        Ok(match self {
            Self::Open => {
                let file = got.returned()?.value;
                if file == INVALID_HANDLE {
                    Progress::Ask(Work::LastError, Self::OpenFailed)
                } else {
                    Progress::Ask(Work::Kernel("GetFileSize", vec![Argument::Value(file), Argument::Value(0)]), Self::Size { file })
                }
            }
            Self::OpenFailed => Progress::Done(Err(got.word()?.ok_or(broken("最後のエラー"))?)),
            Self::Size { file } => match got.returned()?.value {
                0 => close(file, Ok(Vec::new())),
                size => Progress::Ask(Work::Alloc(size), Self::Alloc { file, size }),
            },
            Self::Alloc { file, size } => match got.word()? {
                None => close(file, Err(OUT_OF_MEMORY)),
                Some(at) => Progress::Ask(transfer("ReadFile", file, at, size), Self::Read { file, at }),
            },
            Self::Read { file, at } => {
                let returned = got.returned()?;
                if returned.value == 0 {
                    Progress::Ask(Work::LastError, Self::ReadFailed { file, at })
                } else {
                    let count = returned.blocks.last().and_then(|bytes| bytes.first_chunk::<4>()).ok_or(broken("読んだ数"))?;
                    let text = guest.read_vec(Va::new(at), host_len(u32::from_le_bytes(*count)))?;
                    Progress::Ask(Work::Free(at), Self::Freeing { file, outcome: Ok(text) })
                }
            }
            Self::ReadFailed { file, at } => Progress::Ask(Work::Free(at), Self::Freeing { file, outcome: Err(got.word()?.ok_or(broken("最後のエラー"))?) }),
            Self::Freeing { file, outcome } => close(file, outcome),
            Self::Close(outcome) => {
                got.returned()?;
                Progress::Done(outcome)
            }
        })
    }
}
