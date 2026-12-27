//! HGLOBAL の上の流れの状態。動きは `sake-ole32` の `flow`。

use sake_save::Save;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Ole32Case;
use super::com::Counted;

/// 流れが分け合う中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shared {
    /// 中身のブロックの手。固定のブロックは伸びると変わる。
    pub memory: u32,
    /// 最後の流れが消えるときに、ブロックを解放するか (fDeleteOnRelease)。
    pub delete: bool,
    /// 流れの大きさ。
    pub size: u32,
}

/// 一つの流れ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct View {
    /// 分け合う中身の番号。
    pub shared: u32,
    /// 位置。
    pub at: Spot<u32>,
}

/// 流れの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Spot<T> {
    /// 先頭からのバイト数。
    At(T),
    /// 番号の読み手が Windows で読み終えた所。どこまで読んだかは測っていない。先頭か終わりからの Seek で決まる。
    Adrift(u32),
}

impl<T: Copy> Spot<T> {
    /// 決まっている位置。
    ///
    /// # 契約
    /// - 拒む: 読み手だけが知る位置は `None`
    /// - 後: 先頭からのバイト数 @test(sake::guests wicframe::the_default_host_matches_windows)
    pub const fn known(self) -> Option<T> {
        match self {
            Spot::At(at) => Some(at),
            Spot::Adrift(_) => None,
        }
    }
}

impl View {
    /// 流れの位置。
    ///
    /// # 契約
    /// - 拒む: 読み手だけが知る位置は `AdriftStream` で止まる
    /// - 後: 先頭からのバイト数 @test(sake::guests olestream::the_default_host_matches_windows)
    pub fn at(self, api: &'static str) -> Result<u32, End> {
        self.at.known().ok_or(unsupported(api, Ole32Case::AdriftStream))
    }
}

/// 作った流れと、その中身。
#[derive(Debug, Default, Save)]
pub struct Streams {
    /// 流れ (COM の区画の番地から)。
    pub views: Counted<View>,
    /// 中身 (番号から)。参照の数は、分け合う流れの数。
    pub shared: Counted<Shared>,
    /// 次の中身の番号。
    pub next: u32,
}
