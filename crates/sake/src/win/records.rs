//! スレッドの記録 ([`sake_kernel32_core::thread::records`]) への、DLL からの入口。

pub use sake_kernel32_core::thread::records::*;

use sake_kernel32_core::thread::priority::Priority;

use crate::end::End;
use crate::win::{Core, state};

impl Core {
    /// このプロセスの始まった時刻 (FILETIME)。
    ///
    /// # 契約
    /// - 後: 最初のスレッドの始まりの時刻 @test(sake::guests wtsquery::the_default_host_matches_windows)
    #[must_use]
    pub const fn process_created(&self) -> u64 {
        self.records.process_life().created
    }

    /// 番号 `id` のスレッドが動いているか。
    ///
    /// # 契約
    /// - 後: 記録があり、終わっていなければ真 @test(sake::guests avrtset::the_default_host_matches_windows)
    #[must_use]
    pub fn thread_runs(&self, id: u32) -> bool {
        self.records.thread(id).is_some()
    }

    /// `id` のスレッドが時間を守る仕事に入る ([`Records::lend_priority`])。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ内部の不変条件の違反
    /// - 後: 優先度は `priority` で、入る前の優先度を覚える @test(sake::guests avrtset::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Priority) -> Result<(), End>)]
    pub fn lend_priority(&mut self, id: u32, priority: Priority) -> Result<(), End> {
        self.records.lend_priority(id, priority).ok_or(state("仕事に入るスレッドの記録が無い"))
    }

    /// `id` のスレッドが時間を守る仕事から抜ける ([`Records::return_priority`])。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ内部の不変条件の違反
    /// - 後: 入る前の優先度に戻る @test(sake::guests avrtset::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), End>)]
    pub fn return_priority(&mut self, id: u32) -> Result<(), End> {
        self.records.return_priority(id).ok_or(state("仕事から抜けるスレッドの記録が無い"))
    }
}
