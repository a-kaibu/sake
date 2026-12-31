//! 動いているプログラムの番地の幅。

pub use sake_kernel32_core::word::Word;

use super::Windows;

impl Windows {
    /// 動いているプログラムの番地の幅。
    ///
    /// # 契約
    /// - 後: PE32+ のプロセスなら広い語 @test(sake::guests x64locks::the_default_host_matches_windows)
    #[must_use]
    pub const fn word(&self) -> Word {
        if self.is_wide() { Word::Wide } else { Word::Narrow }
    }
}
