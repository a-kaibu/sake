//! 番号を順に渡して、閉じるまで覚えるハンドルの表 (イベントログの登録、サービス制御マネージャー)。

#[cfg(test)]
mod tests;

use sake_ordered::BTreeSet;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

/// ハンドルの間隔。
const STEP: u32 = 8;

/// 開いたハンドル。
#[derive(Debug, Default, Save)]
pub struct Opened {
    /// 閉じていないハンドル。
    open: BTreeSet<u32>,
    /// これまでに渡した数。
    made: u32,
}

impl Opened {
    /// `first` から始まる番号の新しいハンドルと、それが最初のハンドルか。数が尽きれば `None`。
    ///
    /// # 契約
    /// - 後: ハンドルは開いている他のハンドルと違う @test(prop_handles_are_distinct_until_closed)
    pub fn add(&mut self, first: u32) -> Option<(u32, bool)> {
        let handle = self.made.checked_mul(STEP)?.checked_add(first)?;
        self.made = self.made.checked_add(1)?;
        self.open.insert(handle);
        Some((handle, self.made == 1))
    }

    /// `handle` が開いているか。
    #[must_use]
    pub fn is_open(&self, handle: u32) -> bool {
        self.open.contains(&handle)
    }

    /// `handle` を閉じた答え。
    ///
    /// # 契約
    /// - 後: 開いていれば閉じて TRUE (最後のエラーは変えない)、他は FALSE と `ERROR_INVALID_HANDLE` @test(prop_handles_are_distinct_until_closed)
    pub fn close(&mut self, handle: u32) -> Answer {
        if self.open.remove(&handle) { Answer::new(1) } else { Answer::fail(WinError::INVALID_HANDLE, 0) }
    }
}
