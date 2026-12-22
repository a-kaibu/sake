//! ファイルの範囲の錠の掛け方 (共有と排他) と、それが拒む使い方。
//!
//! Windows 実機 (guest/filelockex.golden) で測った規則: 共有の錠は、掛けたハンドルのものも含めて全ての書き込みと、重なる排他の錠を
//! 拒む。排他の錠は、他のハンドルの読み書きと共有の錠、全ての排他の錠を拒む。

/// 錠の掛け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// 共有 (LockFileEx の LOCKFILE_EXCLUSIVE_LOCK 無し)。
    Shared,
    /// 排他 (LockFile と、LOCKFILE_EXCLUSIVE_LOCK)。
    Exclusive,
}

/// 錠の掛かった範囲の使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    /// 読む。
    Read,
    /// 書く。
    Write,
}

impl Hold {
    /// この掛け方の錠が、重なる範囲の読み書き `usage` を拒むか。`own` は錠を掛けたハンドルでの読み書きか。
    ///
    /// # 契約
    /// - 後: 共有の錠は誰の書き込みも、排他の錠は他のハンドルの読み書きを拒む @kani(file_holds_refuse) @test(sake::guests filelockex::the_default_host_matches_windows)
    #[flux_rs::sig(fn(Hold, bool, Usage) -> bool)]
    #[must_use]
    pub const fn refuses_use(self, own: bool, usage: Usage) -> bool {
        match (self, usage) {
            (Hold::Shared, Usage::Read) => false,
            (Hold::Shared, Usage::Write) => true,
            (Hold::Exclusive, Usage::Read | Usage::Write) => !own,
        }
    }

    /// この掛け方の錠が、重なる範囲の新しい錠 `wanted` を拒むか。`own` は同じハンドルでの新しい錠か。
    ///
    /// # 契約
    /// - 後: 排他は誰の錠の上にも掛からず、共有は他のハンドルの排他の錠の上にだけ掛からない @kani(file_holds_refuse) @test(sake::guests filelockex::the_default_host_matches_windows)
    #[flux_rs::sig(fn(Hold, bool, Hold) -> bool)]
    #[must_use]
    pub const fn refuses_lock(self, own: bool, wanted: Hold) -> bool {
        match (self, wanted) {
            (Hold::Shared, Hold::Shared) => false,
            (Hold::Exclusive, Hold::Shared) => !own,
            (Hold::Shared | Hold::Exclusive, Hold::Exclusive) => true,
        }
    }
}

#[cfg(kani)]
mod proofs;
