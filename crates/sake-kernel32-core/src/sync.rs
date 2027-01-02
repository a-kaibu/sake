//! 同期の物の状態: 名前空間とハンドルの数、mutex の表と、それらを引く鍵。欄は外から触れない。

use kome::Prot;
use sake_save::Save;

mod mutexes;
pub mod creators;
pub mod named;
mod objects;
pub mod shares;

pub use mutexes::Mutexes;
pub use objects::{Closed, Entry, ObjectName, Objects, Shared};

/// mutex を引く鍵 (作った順の番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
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

    /// 鍵の番号。
    #[must_use]
    pub const fn number(self) -> u32 {
        self.0
    }
}

/// NT ハンドルで共有する資源の鍵 (ハンドルを作るたびの番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct ShareKey(u32);

impl ShareKey {
    /// 番号 `number` の鍵。
    ///
    /// # 契約
    /// - 後: 同じ番号の鍵は等しい @test(shares::tests::a_shared_name_blocks_every_case)
    #[must_use]
    pub const fn new(number: u32) -> ShareKey {
        ShareKey(number)
    }
}

/// パイプの端の識別 (ハンドルの指すもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct EndKey(u32);

impl EndKey {
    /// 番号 `number` の端の識別。
    #[must_use]
    pub const fn new(number: u32) -> EndKey {
        EndKey(number)
    }
}

/// 写像の権限 (CreateFileMappingA の保護の指定の PAGE_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum SectionProtect {
    /// PAGE_READONLY
    ReadOnly,
    /// PAGE_READWRITE
    ReadWrite,
    /// PAGE_WRITECOPY
    WriteCopy,
    /// PAGE_EXECUTE_READ
    ExecuteRead,
    /// PAGE_EXECUTE_READWRITE
    ExecuteReadWrite,
}

/// 見え方の権限 (MapViewOfFile のアクセスから決まる、VirtualQuery の AllocationProtect)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum ViewKind {
    /// アクセス 0 (PAGE_NOACCESS)。
    NoAccess,
    /// 読むだけ (PAGE_READONLY)。
    Read,
    /// 読み書き (PAGE_READWRITE)。
    Write,
    /// 読んで実行 (PAGE_EXECUTE_READ)。
    ExecuteRead,
    /// 読み書きと実行 (PAGE_EXECUTE_READWRITE)。
    ExecuteWrite,
    /// 書くまで共有 (PAGE_WRITECOPY)。
    Copy,
    /// 書くまで共有して実行 (PAGE_EXECUTE_WRITECOPY)。
    ExecuteCopy,
}

impl ViewKind {
    /// VirtualQuery の見え方の `PAGE_*`。
    ///
    /// # 契約
    /// - 後: NOACCESS 1、READONLY 2、READWRITE 4、WRITECOPY 8、EXECUTE_READ 0x20、EXECUTE_READWRITE 0x40、EXECUTE_WRITECOPY 0x80 (guest/filemap2.golden の rw.*・xrw.*) @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap2::the_default_host_matches_windows)
    #[must_use]
    pub const fn value(self) -> u32 {
        match self {
            ViewKind::NoAccess => 0x01,
            ViewKind::Read => 0x02,
            ViewKind::Write => 0x04,
            ViewKind::Copy => 0x08,
            ViewKind::ExecuteRead => 0x20,
            ViewKind::ExecuteWrite => 0x40,
            ViewKind::ExecuteCopy => 0x80,
        }
    }

    /// 見え方を置く kome の権限 (書くまで共有する見え方は書き込み時の複製)。
    ///
    /// # 契約
    /// - 後: NOACCESS は無し、読むだけは読み、読み書きは読み書き、実行はそれに実行を足し、書くまで共有は読み (と実行) の書き込み時の複製 @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows)
    #[must_use]
    pub const fn prot(self) -> Prot {
        match self {
            ViewKind::NoAccess => Prot::NONE,
            ViewKind::Read => Prot::READ,
            ViewKind::Write => Prot::READ_WRITE,
            ViewKind::ExecuteRead => Prot::READ_EXECUTE,
            ViewKind::ExecuteWrite => Prot::READ_WRITE_EXECUTE,
            ViewKind::Copy => Prot::READ.copy_on_write(),
            ViewKind::ExecuteCopy => Prot::READ_EXECUTE.copy_on_write(),
        }
    }
}
