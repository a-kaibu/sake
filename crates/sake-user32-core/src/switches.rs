//! WINNLSEnableIME の、スレッドごとの IME の入り切り。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_ordered::BTreeSet;
use sake_save::Save;

/// スレッドごとの IME の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Switches {
    /// WINNLSEnableIME で IME を切ったスレッド。
    #[save(1)]
    off: BTreeSet<ThreadId>,
}

impl Switches {
    /// スレッド `thread` の IME が入っているか。
    ///
    /// # 契約
    /// - 後: 切っていなければ真 @test(each_thread_keeps_its_own_switch)
    #[must_use]
    pub fn is_on(&self, thread: ThreadId) -> bool {
        !self.off.contains(&thread)
    }

    /// スレッド `thread` の IME を入り切りする。
    ///
    /// # 契約
    /// - 後: そのスレッドだけが `on` になる @test(each_thread_keeps_its_own_switch)
    pub fn set(&mut self, thread: ThreadId, on: bool) {
        if on {
            self.off.remove(&thread);
        } else {
            self.off.insert(thread);
        }
    }

    /// スレッド `thread` が終わった。
    ///
    /// # 契約
    /// - 後: そのスレッドの入り切りを忘れて、入った状態になる @test(each_thread_keeps_its_own_switch) @test(sake::guests winnls::the_default_host_matches_windows)
    pub fn exited(&mut self, thread: ThreadId) {
        self.off.remove(&thread);
    }
}
