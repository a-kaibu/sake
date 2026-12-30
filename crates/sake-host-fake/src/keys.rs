//! 入力の台本の付け外し。

use super::*;

impl FakeHost {
    /// これから受ける呼び出しを、台本 `script` に従わせる (回数は 0 から数え直す)。
    pub fn set_script(&mut self, script: Script) {
        self.acting = Acting::new(script);
    }

    /// 実行だけが消えて、外の世界はそのまま残った形にする: 開いたファイルは閉じ、終端を待つ要求は脇に置く。保存を開く実行が同じ要求を
    /// 出し直したら、初めに受けたときの結果と時刻で終端する (書き込みを二度行わず、失敗の台本の回数も増やさない)。[`FakeHost::attach`] を
    /// 呼ぶまで、台本の回数は数えない。
    pub fn detach(&mut self) {
        self.open.clear();
        self.detached = std::mem::take(&mut self.waiting);
        self.detached.retain(|waiting| !waiting.delivered);
        self.attaching = true;
    }

    /// 保存を開き終えた。
    pub const fn attach(&mut self) {
        self.attaching = false;
    }

    /// 台本がこの呼び出しを失敗させるなら `Err`。
    pub(super) fn scripted(&mut self, call: Call) -> Result<(), StorageError> {
        if self.attaching {
            return Ok(());
        }
        self.acting.fault(call).map_or(Ok(()), Err)
    }

    /// 脇に置いた要求に同じものがあれば、番号を `ticket` に替えて、受けた順の元の所へ戻す。
    pub(super) fn reattach(&mut self, ticket: Ticket, asked: &Asked) -> bool {
        let Some(at) = self.detached.iter().position(|waiting| waiting.asked == *asked) else { return false };
        let mut waiting = self.detached.remove(at);
        waiting.finished.ticket = ticket;
        let at = self.waiting.partition_point(|other| other.order < waiting.order);
        self.waiting.insert(at, waiting);
        true
    }
}
