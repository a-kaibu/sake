//! 遅れたり途中で切れたりする転送。

use super::*;

impl FakeHost {
    /// `path` のファイルの長さ (ファイルでなければ 0)。
    pub(super) fn length(&self, path: &HostPath) -> u64 {
        self.files.get(path).map_or(0, |contents| len64(contents.len()))
    }

    /// `path` がディレクトリか (根、作ったディレクトリ、またはどれかのファイルかディレクトリの途中にある)。
    ///
    /// # 契約
    /// - 前: `path` は大文字と小文字の違いを除いた形
    /// - 後: 道筋が根か、作ったディレクトリか、どれかのファイルかディレクトリの道筋の途中にあれば真 @test(directory_changes_agree_between_the_native_and_fake_hosts)
    pub(super) fn is_directory(&self, path: &HostPath) -> bool {
        let parts = path.parts();
        let inside = |other: &HostPath| other.parts().len() > parts.len() && other.parts().starts_with(parts);
        parts.is_empty() || self.directories.contains(path) || self.files.paths().any(inside) || self.directories.iter().any(inside)
    }

    /// `path` かその途中がファイルか。
    ///
    /// # 契約
    /// - 前: `path` は大文字と小文字の違いを除いた形
    /// - 後: どれかのファイルの道筋が `path` の前の部分か `path` と同じなら真 @test(directory_changes_agree_between_the_native_and_fake_hosts)
    pub(super) fn passes_file(&self, path: &HostPath) -> bool {
        self.files.paths().any(|file| path.parts().starts_with(file.parts()))
    }

    /// `path` の下に何かあるか。
    ///
    /// # 契約
    /// - 前: `path` は大文字と小文字の違いを除いた形
    /// - 後: どれかのファイルかディレクトリが `path` の下にあれば真 @test(directory_changes_agree_between_the_native_and_fake_hosts)
    pub(super) fn has_children(&self, path: &HostPath) -> bool {
        let parts = path.parts();
        let inside = |other: &HostPath| other.parts().len() > parts.len() && other.parts().starts_with(parts);
        self.files.paths().any(inside) || self.directories.iter().any(inside)
    }

    /// 失敗を指定していればその失敗。開いていないファイルなら Failed。読み出しは位置からの内容 (一度に `chunk` まで、終わりで短い)、書き込みは位置へ書き (一度に `chunk` まで、足りなければ 0 で伸ばす) その量、長さを変える要求は切り詰めるか 0 で伸ばして 0。
    #[flux_rs::spec(fn(&mut Self, &Transfer) -> (IoOutcome, Vec<u8>))]
    pub(super) fn transfer(&mut self, transfer: &Transfer) -> (IoOutcome, Vec<u8>) {
        let scripted = self.scripted(Call::Transfer).err();
        if let Some(error) = scripted.or(self.behavior.fail) {
            return (IoOutcome::Failed { error: error.code(), transferred: 0 }, Vec::new());
        }
        let failed = (IoOutcome::Failed { error: StorageError::Failed.code(), transferred: 0 }, Vec::new());
        match transfer {
            Transfer::Read { file, offset, len } => {
                let Some(contents) = self.open.get(file).and_then(|path| self.files.get(path.as_ref())) else { return failed };
                let len = self.behavior.chunk.map_or(*len, |chunk| chunk.min(*len));
                let start = usize::clamped(*offset).min(contents.len());
                let end = start.saturating_add(host_len(len)).min(contents.len());
                let data = contents.get(start..end).map_or_default(<[u8]>::to_vec);
                (IoOutcome::Done { transferred: len64(data.len()) }, data)
            }
            Transfer::Write { file, offset, data } => {
                let Some(contents) = self.open.get(file).and_then(|path| self.files.get_mut(path.as_ref())) else {
                    return failed;
                };
                // 短い転送: 一度に `chunk` バイトまでしか書かない。
                let data = data.bytes();
                let end = self.behavior.chunk.map_or(data.len(), |chunk| host_len(chunk).min(data.len()));
                let data = data.get(..end).unwrap_or(data);
                let start = usize::clamped(*offset);
                let end = start.saturating_add(data.len());
                if contents.len() < end {
                    contents.resize(end, 0);
                }
                match contents.get_mut(start..end) {
                    Some(target) => target.copy_from_slice(data),
                    None => return failed,
                }
                (IoOutcome::Done { transferred: len64(data.len()) }, Vec::new())
            }
            Transfer::Resize { file, len } => {
                let Some(contents) = self.open.get(file).and_then(|path| self.files.get_mut(path.as_ref())) else {
                    return failed;
                };
                let Ok(len) = usize::try_from(*len) else { return failed };
                contents.resize(len, 0);
                (IoOutcome::Done { transferred: 0 }, Vec::new())
            }
        }
    }
}

impl Transfers for FakeHost {
    /// # 契約
    /// - 後: 受けた数を一つ増やし、今の振る舞いで転送した結果を、`now` に遅れを足した時刻に (重複を指定すれば二度) 通知する転送として積む @test(short_transfers_are_continued_until_the_request_is_whole)
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant) {
        let asked = self.asked(&transfer);
        if self.reattach(ticket, &asked) {
            return;
        }
        let order = self.submitted;
        self.submitted = self.submitted.saturating_add(1);
        let delay = self.acting.delay();
        let (outcome, data) = self.transfer(&transfer);
        let ready = now.checked_add(self.behavior.latency).and_then(|ready| ready.checked_add(delay)).unwrap_or(now);
        let deliveries = if self.behavior.duplicate { 2 } else { 1 };
        self.waiting.push(Waiting { order, asked, ready, finished: Finished { ticket, outcome, data }, deliveries, delivered: false });
    }

    /// # 契約
    /// - 後: 取消の数を一つ増やす。取消に応じるなら、その要求のまだ通知の時刻が来ていない転送を、今の時刻に取り消された結果で通知するものにする @test(a_process_exit_cancels_a_pending_read)
    fn cancel(&mut self, io: IoId, now: Instant) {
        self.cancels = self.cancels.saturating_add(1);
        if self.behavior.cancel == CancelPolicy::Ignore {
            return;
        }
        for waiting in &mut self.waiting {
            if waiting.finished.ticket.io == io && waiting.ready > now {
                waiting.ready = now;
                waiting.finished.outcome = IoOutcome::Cancelled { transferred: 0 };
                waiting.finished.data.clear();
            }
        }
    }

    /// # 契約
    /// - 拒む: 通知の時刻が `now` までの転送が無ければ `None` @test(slow_storage_does_not_change_the_result_and_time_passes)
    /// - 後: 積んだ順で最初の時刻の来た転送の結果。通知の残りが無くなれば外す @test(duplicate_completions_are_ignored)
    fn poll(&mut self, now: Instant) -> Option<Finished> {
        let at = self.waiting.iter().position(|waiting| waiting.ready <= now)?;
        let waiting = self.waiting.get_mut(at)?;
        waiting.deliveries = waiting.deliveries.saturating_sub(1);
        waiting.delivered = true;
        if waiting.deliveries == 0 { Some(self.waiting.remove(at).finished) } else { Some(waiting.finished.clone()) }
    }

    /// # 契約
    /// - 後: 積んだ転送が無ければ `Idle` @test(the_fake_host_follows_the_model)。時刻を答えるなら積んだ転送の最も早い通知の時刻の `At` @test(slow_storage_does_not_change_the_result_and_time_passes)。答えないなら、通知の時刻の来た転送があればその最も早い時刻の `At`、無ければ `Pending` @test(unannounced_completions_give_the_same_run_without_idle_waits)
    fn next_ready(&mut self) -> Ready {
        let Some(first) = self.waiting.iter().map(|waiting| waiting.ready).min() else { return Ready::Idle };
        match self.behavior.timing {
            Timing::Announced => Ready::At(first),
            Timing::Unannounced if first <= self.now => Ready::At(first),
            Timing::Unannounced => Ready::Pending,
        }
    }

    /// # 契約
    /// - 前: 積んだ転送があるか、`until` がある
    /// - 後: 仮想の時刻を、積んだ転送の最も早い通知の時刻と `until` の早い方 (今より前なら今) にする。時刻が進まず通知の時刻の来た転送も無ければ空回りの数を一つ増やす @test(unannounced_completions_give_the_same_run_without_idle_waits)
    fn await_ready(&mut self, until: Option<Instant>) {
        let first = self.waiting.iter().map(|waiting| waiting.ready).min();
        let target = match (first, until) {
            (Some(first), Some(until)) => Some(first.min(until)),
            (Some(at), None) | (None, Some(at)) => Some(at),
            (None, None) => None,
        };
        let before = self.now;
        if let Some(target) = target {
            self.now = self.now.max(target);
        }
        let finished = first.is_some_and(|first| first <= self.now);
        if self.now == before && !finished {
            self.idle_awaits = self.idle_awaits.saturating_add(1);
        }
    }
}
