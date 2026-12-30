//! 記憶域の口と、JavaScript の答えの読み方。

use sake_node_core::wire;

use super::*;

impl Namespace for JsHost {
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        imports::open(&wire::names(path), wire::opening(how))
    }

    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        imports::change(&wire::names(path), wire::changing(change))
    }

    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        imports::relocate(&wire::names(from), &wire::names(to), wire::relocating(how))
    }

    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        imports::hard_link(&wire::names(existing), &wire::names(name))
    }

    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        imports::identify(&wire::names(path))
    }

    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let mut listed = wire::listing(&imports::list(&wire::names(path))?).ok_or(StorageError::Failed)?;
        listed.sort();
        Ok(listed)
    }

    fn close(&mut self, file: FileToken) {
        imports::close(file.0);
    }
}

impl Transfers for JsHost {
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, _now: Instant) {
        let (outcome, data) = match JsHost::transfer(&transfer) {
            Ok((transferred, data)) => (IoOutcome::Done { transferred }, data),
            Err(error) => (IoOutcome::Failed { error: error.code(), transferred: 0 }, Vec::new()),
        };
        self.finished.push_back(Finished { ticket, outcome, data });
    }

    fn cancel(&mut self, _io: IoId, _now: Instant) {
        // 要求は受けた時点で終端している。取消より完了が先に決まっている。
    }

    fn poll(&mut self, _now: Instant) -> Option<Finished> {
        self.finished.pop_front()
    }

    fn next_ready(&mut self) -> Ready {
        // 要求は受けた時点で終端しているので、時刻の分からない要求は無い。
        if self.finished.is_empty() { Ready::Idle } else { Ready::At(Instant::ZERO) }
    }

    fn await_ready(&mut self, until: Option<Instant>) {
        let ready = self.next_ready();
        await_settled(self, ready, until);
    }
}
