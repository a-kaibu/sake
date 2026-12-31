//! ゲストの開いたファイルの全体を、読む・書き直す・切る頼み。済むまで土台が呼んだスレッドを待たせる。ファイルはゲストのものなので、
//! 済んでも閉じない。

pub mod sole;

use sake_host::FoldedPath;
use sake_kernel32_core::handles::FileKey;
use sake_save::Save;
use sake_winapi::step::Ask;

use crate::seek::Seeking;
use crate::whole::Unread;

/// 開いたファイル `file` の全体への働きかけ。答えは [`Act::Read`] なら中身、他は空。済まなければその訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rework {
    /// ゲストの開いたファイル。
    pub file: FileKey,
    /// すること。
    pub act: Act,
}

/// 開いたファイルの全体にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// 全体を読む。位置は動かさない。
    Read,
    /// 先頭から書く。位置は書いた終わりになる。
    Write(Vec<u8>),
    /// 長さを変える。位置は動かさない。
    Resize(u32),
}

impl Ask for Rework {
    type Reply = Result<Vec<u8>, Unread>;
}

/// 出した [`Rework`] の要求。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Doing {
    /// 全体を読んでいる。
    Reading,
    /// この長さを書いている。
    Writing(u32),
    /// この長さにしている。
    Resizing(u32),
}

/// 開いたファイルの全体を書き直す関数の触る所。
pub trait Reworking: Seeking {
    /// FILE_FLAG_OVERLAPPED で開いたファイルか。
    fn overlapped(&self, file: FileKey) -> bool;

    /// 道筋 `path` のファイルを裏にする写像が残っているか。
    fn mapped(&self, path: &FoldedPath) -> bool;
}
