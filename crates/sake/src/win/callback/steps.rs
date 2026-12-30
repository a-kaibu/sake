//! 葉の DLL の続きを受ける関数の表の引き方。

use super::*;

impl Windows {
    /// kernel32 の続き ([`crate::win::leaf::Hooks::kernel32`])。
    ///
    /// # 契約
    /// - 拒む: 実行に kernel32 の葉を入れていなければ内部の不変条件の違反
    /// - 後: kernel32 の葉の続き @test(sake::guests iocp::the_default_host_matches_windows) @test(sake::guests profile::the_default_host_matches_windows)
    pub(in crate::win) fn kernel32_steps(&self) -> Result<crate::win::leaf::Kernel32Steps, End> {
        self.core.leaves.get(Dll::Kernel32).and_then(|leaf| leaf.hooks.kernel32).ok_or(state("kernel32 の続きを受ける葉が無い"))
    }
}
