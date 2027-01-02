//! 記録のとおりに答えるホストの、ファイルと転送。

use super::*;

impl Namespace for Replayer {
    /// # 契約
    /// - 拒む: 次の記録が同じ道筋と開き方の `Open` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_changed_answer_is_found)
    /// - 後: 次の記録が同じ道筋と開き方の `Open` なら位置を進め、記録した答えを返す @test(any_recorded_run_replays_the_same)
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗か無いという答えなら位置を進める。食い違えばそれを覚える @test(a_removed_event_is_found)
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let event = self.take(|| format!("open {path:?} {how:?}"), |event| matches!(event, Event::Open { path: p, how: h, .. } if **p == *path && *h == how));
        let Some(Event::Open { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ道筋と変更の `Change` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_directory_change_is_recorded_and_replayed)
    /// - 後: 次の記録が同じ道筋と変更の `Change` なら位置を進め、記録した答えを返す @test(a_directory_change_is_recorded_and_replayed)
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗なら位置を進める。食い違えばそれを覚える
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let event = self.take(|| format!("change {path:?} {change:?}"), |event| matches!(event, Event::Change { path: p, change: c, .. } if **p == *path && *c == change));
        let Some(Event::Change { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ道筋と移し方の `Relocate` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_relocation_is_recorded_and_replayed)
    /// - 後: 次の記録が同じ道筋と移し方の `Relocate` なら位置を進め、記録した答えを返す @test(a_relocation_is_recorded_and_replayed)
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗なら位置を進める。食い違えばそれを覚える
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        let event = self.take(|| format!("relocate {from:?} {to:?} {how:?}"), |event| matches!(event, Event::Relocate { from: f, to: t, how: h, .. } if **f == *from && **t == *to && *h == how));
        let Some(Event::Relocate { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ二つの道筋の `Link` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_link_is_recorded_and_replayed)
    /// - 後: 次の記録が同じ二つの道筋の `Link` なら位置を進め、記録した答えを返す @test(a_link_is_recorded_and_replayed)
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗なら位置を進める。食い違えばそれを覚える
    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        let event = self.take(|| format!("link {existing:?} {name:?}"), |event| matches!(event, Event::Link { existing: e, name: n, .. } if **e == *existing && **n == *name));
        let Some(Event::Link { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ道筋の `Identify` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_link_is_recorded_and_replayed)
    /// - 後: 次の記録が同じ道筋の `Identify` なら位置を進め、記録した答えを返す @test(a_link_is_recorded_and_replayed)
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗なら位置を進める。食い違えばそれを覚える
    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        let event = self.take(|| format!("identify {path:?}"), |event| matches!(event, Event::Identify { path: p, .. } if **p == *path));
        let Some(Event::Identify { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ道筋の `List` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_listing_is_recorded_and_replayed)
    /// - 後: 次の記録が同じ道筋の `List` なら位置を進め、記録した答えを返す @test(a_listing_is_recorded_and_replayed)
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗なら位置を進める。食い違えばそれを覚える
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let event = self.take(|| format!("list {path:?}"), |event| matches!(event, Event::List { path: p, .. } if **p == *path));
        let Some(Event::List { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 後: 次の記録が同じファイルの `Close` なら位置を進め、何も返さない。違えば食い違いを覚えて何もしない @test(any_recorded_run_replays_the_same)
    fn close(&mut self, file: FileToken) {
        self.take(|| format!("close {file:?}"), |event| matches!(event, Event::Close { file: f } if *f == file));
    }
}

impl Transfers for Replayer {
    /// # 契約
    /// - 後: 次の記録が同じ要求・転送・時刻の `Submit` なら位置を進め、記録の要求の識別と受けた要求の ID の対応を (初めてなら) 覚える。違えば食い違いを覚えて何も覚えない @test(any_recorded_run_replays_the_same)
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant) {
        let key = ticket_key(ticket);
        let same = |event: &Event| matches!(event, Event::Submit { ticket: t, transfer: d, now: n } if *t == key && **d == transfer && *n == now);
        if self.take(|| format!("submit {key:?} {transfer:?} {now:?}"), same).is_some() && !self.ios.iter().any(|(known, _)| *known == key.io) {
            self.ios.push((key.io, ticket.io));
        }
    }

    /// # 契約
    /// - 後: 次の記録が同じ要求と時刻の `Cancel` なら位置を進め、何も返さない。違えば食い違いを覚えて何もしない @test(a_cancelled_read_is_recorded_and_replayed)
    fn cancel(&mut self, io: IoId, now: Instant) {
        let key = IoKey::of(io);
        self.take(|| format!("cancel {key:?} {now:?}"), |event| matches!(event, Event::Cancel { io: i, now: n } if *i == key && *n == now));
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ時刻の `Poll` でないか、記録の答えが無いか、受けていない要求の終端なら `None` (無い答えの他は食い違いを覚える)
    /// - 後: 同じ時刻の `Poll` を進め、前の実行の要求の終端は読み飛ばして、この実行の要求の終端を返す @test(a_run_on_a_reused_host_replays_with_the_old_completion_in_its_record)
    /// - 失敗: 変えうる self.at, self.divergence — 無いという答えなら位置を進める。食い違えばそれを覚える @test(a_removed_event_is_found)
    fn poll(&mut self, now: Instant) -> Option<Finished> {
        loop {
            let event = self.take(|| format!("poll {now:?}"), |event| matches!(event, Event::Poll { now: n, .. } if *n == now));
            let Some(Event::Poll { finished: Some(polled), .. }) = event else { return None };
            if Some(polled.ticket.io.issuer) == self.instance {
                return self.finished(*polled);
            }
            // 前の実行の要求の終端。実行統括は捨てて同じ時刻で取り出し直すので、次の記録へ進む。
        }
    }

    /// # 契約
    /// - 後: 次の記録が`NextReady` なら位置を進め、記録した答えを返す @test(any_recorded_run_replays_the_same)。違えば食い違いを覚えて `Idle` を返す @test(a_removed_event_is_found)
    fn next_ready(&mut self) -> Ready {
        let event = self.take(|| "next_ready".to_owned(), |event| matches!(event, Event::NextReady { .. }));
        let Some(Event::NextReady { ready }) = event else { return Ready::Idle };
        ready
    }

    /// # 契約
    /// - 後: 次の記録が同じ限りの `Await` なら位置を進める。違えば食い違いを覚える @test(any_recorded_run_replays_the_same)
    fn await_ready(&mut self, until: Option<Instant>) {
        self.take(|| format!("await_ready {until:?}"), |event| matches!(event, Event::Await { until: u } if *u == until));
    }
}
