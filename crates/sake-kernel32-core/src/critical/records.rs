//! クリティカルセクションごとに互換層が持つ部分と、待たせたセクションの記録の置き場の使い方。Windows 実機との照合は sake の guest/csreinit.c の縦断試験。

use kome::{ObjectId, ThreadId};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::{Placed, Pool, Slot};

#[cfg(test)]
mod tests;

/// 一つのクリティカルセクションの、互換層が持つ部分。
#[derive(Debug, Default, Save)]
pub struct Section {
    /// 待つスレッドを起こす合図 (初めて待つか起こすときに作る)。
    pub wake: Option<ObjectId>,
    /// 待ったまま終わったスレッドの数 (ゲストの LockCount には数が残る)。
    pub abandoned: u32,
    /// 初めてスレッドが待ったときに置いた記録のアドレス (DebugInfo が指す)。
    pub record: Option<u32>,
}

/// 互換層が持つクリティカルセクションの状態の全て。
#[derive(Debug, Default, Save)]
pub struct Critical {
    /// 初期化したセクション (アドレスごと)。
    pub sections: BTreeMap<u32, Section>,
    /// 待たせたセクションの記録の置き場。
    pub records: Records,
    /// セクションを待っているスレッドと、そのセクションのアドレス。
    pub waiting: BTreeMap<ThreadId, u32>,
}

impl Critical {
    /// スレッド `thread` が終わった。セクションを待ったまま終わったなら覚える。Windows と同じくゲストの LockCount の
    /// 待つスレッドの数は減らさない (guest/tls.golden の process.detach.section.lock_count) ので、削除と初期化し直しは
    /// その数を待つスレッドに数えない。
    ///
    /// # 契約
    /// - 後: `thread` は待つ表から消え、待っていたセクションがあればその終わった数が 1 増える @test(a_thread_that_ends_while_waiting_is_remembered)
    pub fn thread_ended(&mut self, thread: ThreadId) {
        if let Some(cs) = self.waiting.remove(&thread)
            && let Some(section) = self.sections.get_mut(&cs)
        {
            section.abandoned = section.abandoned.saturating_add(1);
        }
    }
}

/// 待たせたセクションの記録の置き場の使い方。
///
/// Windows は初めてスレッドが待つときに記録を取り、セクションの削除で返す。初期化し直しは記録を返さない (DebugInfo を記録なしの印に戻すだけ)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Records {
    /// 置き場のアドレス (初めてスレッドが待つときに取る)。
    pool: Option<u32>,
    /// まだ一度も使っていない記録の最初の番号。
    next: u32,
    /// 返された記録の番号 (後に返されたものから使う)。
    free: Vec<u32>,
}

/// 置き場の外の記録を返そうとした。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stray;

impl Records {
    /// 置き場のアドレス。まだ取っていなければ `None`。
    #[must_use]
    pub const fn pool(&self) -> Option<u32> {
        self.pool
    }

    /// 取った置き場 `pool` を使い始める。
    pub const fn place(&mut self, pool: u32) {
        self.pool = Some(pool);
    }

    /// 形 `shape` の置き場から記録を一つ取り、そのアドレスを答える。
    ///
    /// # 契約
    /// - 拒む: 置き場が無いか、空いた記録が無ければ `None`
    /// - 後: 後に返された記録から先に、返された記録が無ければまだ使っていない次の記録 @test(records_are_handed_out_once_and_reused_last_first)
    #[must_use]
    pub fn take(&mut self, shape: Pool) -> Option<u32> {
        let pool = self.pool?;
        let returned = self.free.last().copied();
        let slot = returned.absent(Absent::Omitted, self.next);
        let address = shape.record_at(Slot { pool, slot })?;
        match returned {
            Some(_) => {
                self.free.pop();
            }
            None => self.next = slot.saturating_add(1),
        }
        Some(address)
    }

    /// アドレス `address` の記録を返す。
    ///
    /// # 契約
    /// - 拒む: 置き場が無いか、置き場の最初の記録より前のアドレスなら [`Stray`]
    /// - 後: 次の [`Records::take`] がその記録を答える @test(records_are_handed_out_once_and_reused_last_first)
    pub fn give_back(&mut self, shape: Pool, address: u32) -> Result<(), Stray> {
        let slot = self.pool.and_then(|pool| shape.slot_of(Placed { pool, address })).ok_or(Stray)?;
        self.free.push(slot);
        Ok(())
    }
}
