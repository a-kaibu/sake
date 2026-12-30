//! 台本のとおりに答えるホストの、ファイルと転送。

use super::*;

impl Namespace for Scripted {
    /// # 契約
    /// - 拒む: 記録に無い開き方なら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ道筋と開き方の最初の記録を台本から外し、その答えを返す @test(any_recorded_run_replays_the_same)
    /// - 失敗: 変えうる self.missing, self.opens — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える @test(a_removed_event_is_found)
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.opens.iter().position(|(p, h, _)| p == path && *h == how)
        {
            let (_, _, result) = self.opens.remove(at);
            return result;
        }
        self.miss(format!("open {path:?} {how:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 拒む: 記録に無い変更なら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ道筋と変更の最初の記録を台本から外し、その答えを返す @test(a_directory_change_is_recorded_and_replayed)
    /// - 失敗: 変えうる self.missing, self.changes — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.changes.iter().position(|(p, c, _)| p == path && *c == change)
        {
            let (_, _, result) = self.changes.remove(at);
            return result;
        }
        self.miss(format!("change {path:?} {change:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 拒む: 記録に無い移し方なら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ道筋と移し方の最初の記録を台本から外し、その答えを返す @test(a_relocation_is_recorded_and_replayed)
    /// - 失敗: 変えうる self.missing, self.relocations — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.relocations.iter().position(|(f, t, h, _)| f == from && t == to && *h == how)
        {
            let (_, _, _, result) = self.relocations.remove(at);
            return result;
        }
        self.miss(format!("relocate {from:?} {to:?} {how:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 拒む: 記録に無いリンクなら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ二つの道筋の最初の記録を台本から外し、その答えを返す @test(a_link_is_recorded_and_replayed)
    /// - 失敗: 変えうる self.missing, self.linked — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える
    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.linked.iter().position(|(e, n, _)| e == existing && n == name)
        {
            let (_, _, result) = self.linked.remove(at);
            return result;
        }
        self.miss(format!("link {existing:?} {name:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 拒む: 記録に無い見分けなら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ道筋の最初の記録を台本から外し、その答えを返す @test(a_link_is_recorded_and_replayed)
    /// - 失敗: 変えうる self.missing, self.identified — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える
    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.identified.iter().position(|(p, _)| p == path)
        {
            let (_, result) = self.identified.remove(at);
            return result;
        }
        self.miss(format!("identify {path:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 拒む: 記録に無い一覧なら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ道筋の最初の記録を台本から外し、その答えを返す @test(a_listing_is_recorded_and_replayed)
    /// - 失敗: 変えうる self.missing, self.lists — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.lists.iter().position(|(p, _)| p == path)
        {
            let (_, result) = self.lists.remove(at);
            return result;
        }
        self.miss(format!("list {path:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 後: 何もしない (閉じることは再生の入力に関わらない) @test(any_recorded_run_replays_the_same)
    fn close(&mut self, _file: FileToken) {}
}

impl Transfers for Scripted {
    /// # 契約
    /// - 後: 食い違いがまだ無く記録に答えがあれば、その終端を取り出す列の終わりへ足す。無ければ食い違いを覚える @test(any_recorded_run_replays_the_same)
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, _now: Instant) {
        match self.answer(ticket, &transfer).filter(|_| self.missing.is_none()) {
            Some(Ended { outcome, data }) => self.ready.push_back(Finished { ticket, outcome, data }),
            None => self.miss(format!("submit {:?} {transfer:?}", ticket_key(ticket))),
        }
    }

    /// # 契約
    /// - 後: 何もしない (転送は受けた時刻に終端していて、取消より完了が先に決まっている) @test(a_cancelled_read_is_recorded_and_replayed)
    fn cancel(&mut self, _io: IoId, _now: Instant) {
        // 転送は受けた時刻に終端している。取消より完了が先に決まっている。
    }

    /// # 契約
    /// - 拒む: 取り出す終端が無ければ `None`
    /// - 後: 受けた順の最初の終端を取り出す @test(any_recorded_run_replays_the_same)
    fn poll(&mut self, _now: Instant) -> Option<Finished> {
        self.ready.pop_front()
    }

    /// # 契約
    /// - 後: 取り出す終端が無ければ `Idle`、あれば今の時刻の `At` (終端は受けた時刻に決まっていて、時刻の分からない要求は無い) @test(any_recorded_run_replays_the_same)
    fn next_ready(&mut self) -> Ready {
        if self.ready.is_empty() { Ready::Idle } else { Ready::At(self.now) }
    }

    /// # 契約
    /// - 前: 待っている要求があるか、`until` がある
    /// - 後: 取り出す終端があればすぐ戻る。無ければ時刻を `until` まで進める (要求は受けた時刻に終端するので、他に待つ要求は無い) @test(any_recorded_run_replays_the_same)
    fn await_ready(&mut self, until: Option<Instant>) {
        if self.ready.is_empty()
            && let Some(until) = until
        {
            self.now = self.now.max(until);
        }
    }
}
