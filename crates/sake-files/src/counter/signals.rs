//! シグナルを読む口の操作。

use super::Counter;
use crate::interest::Side;
use crate::store::Store;
use crate::table::{Status, Target};
use crate::{Answer, Files, Refusal};

impl<S: Store> Files<S> {
    /// `mask` のシグナルを読む口を、空いている記述子に開く。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 読むシグナルは `mask` @test(signal_descriptors_match_linux)
    pub fn signals(&mut self, mask: u64, status: Status, close_on_exec: bool) -> Answer<i32> {
        self.table.counter(Counter::Signals { mask, seen: 0 }, status, close_on_exec)
    }

    /// シグナルを読む口の、読むシグナル。シグナルの口でなければ `None`。
    #[must_use]
    pub fn signal_mask(&self, fd: i32) -> Option<u64> {
        let Target::Counter(id) = self.table.description(fd).ok()?.target else { return None };
        match self.table.counter_state(id) {
            Ok(Counter::Signals { mask, .. }) => Some(mask),
            Ok(Counter::Event { .. } | Counter::Alarm(_)) | Err(_) => None,
        }
    }

    /// シグナルを読む口の、読むシグナルを替える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、シグナルの口でなければ `Refusal::Invalid`
    /// - 後: 読むシグナルは `mask` で、読めるようになれば見張る epoll が起きる @test(signal_descriptors_match_linux)
    pub fn set_signal_mask(&mut self, fd: i32, mask: u64) -> Answer<()> {
        let Target::Counter(id) = self.table.description(fd)?.target else { return Err(Refusal::Invalid.into()) };
        let Counter::Signals { mask: watched, seen } = self.table.counter_mut(id)? else { return Err(Refusal::Invalid.into()) };
        *watched = mask;
        *seen = 0;
        let pending = self.table.pending_signals;
        self.notice_signals(pending);
        Ok(())
    }

    /// 呼んでいるスレッドに残っているシグナルを `pending` にする。読むシグナルの増えた口があれば、見張る epoll を起こす。
    ///
    /// # 契約
    /// - 後: シグナルの口は、読むシグナルが `pending` にあれば読める @test(signal_descriptors_match_linux)
    pub fn notice_signals(&mut self, pending: u64) {
        self.table.pending_signals = pending;
        let mut grown = Vec::new();
        for (id, counter) in &mut self.table.counters {
            if let Counter::Signals { mask, seen } = counter {
                let now = *mask & pending;
                if now & !*seen != 0 {
                    grown.push(*id);
                }
                *seen = now;
            }
        }
        for id in grown {
            self.table.wake(id, Side::Both, 0x1);
        }
    }
}
