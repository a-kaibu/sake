//! 同期の物の状態: 名前空間とハンドルの数、mutex の表と、それらを引く鍵。欄は外から触れない。

use sake_save::Save;

mod mutexes;
mod objects;

pub use mutexes::Mutexes;
pub use objects::{Closed, Entry, ObjectName, Objects, Shared};

/// mutex を引く鍵 (作った順の番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct MutexKey(u32);

impl MutexKey {
    /// 番号 `number` の鍵。
    ///
    /// # 契約
    /// - 後: 同じ番号の鍵は等しい @test(handles_are_counted_until_the_last_close)
    #[must_use]
    pub const fn new(number: u32) -> MutexKey {
        MutexKey(number)
    }
}

/// 写像の鍵 (プロセスの中で写像を一つに決める番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct SectionKey(u32);

impl SectionKey {
    /// 番号 `number` の写像の鍵。
    ///
    /// # 契約
    /// - 後: 同じ番号の鍵は等しい @test(handles_are_counted_until_the_last_close)
    #[must_use]
    pub const fn new(number: u32) -> SectionKey {
        SectionKey(number)
    }
}

/// パイプの端の鍵。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct EndKey(u32);

impl EndKey {
    /// 番号 `number` の端の鍵。
    ///
    /// # 契約
    /// - 後: 同じ番号の鍵は等しい @test(handles_are_counted_until_the_last_close)
    #[must_use]
    pub const fn new(number: u32) -> EndKey {
        EndKey(number)
    }
}
