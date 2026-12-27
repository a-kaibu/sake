//! クリティカルセクションごとに互換層が持つ部分と、待たせたセクションの記録の置き場の使い方。Windows 実機との照合は sake の guest/csreinit.c の縦断試験。

use kome::ObjectId;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::{Placed, Pool, Slot};

#[cfg(test)]
mod tests;

/// 一つのクリティカルセクションの、互換層が持つ部分。
#[derive(Debug, Default, Save)]
pub struct Section {
    /// 待つスレッドを起こす合図 (初めて待つか起こすときに作る)。
    #[save(1)]
    pub wake: Option<ObjectId>,
    /// 待ったまま終わったスレッドの数 (ゲストの LockCount には数が残る)。
    #[save(2)]
    pub abandoned: u32,
    /// 初めてスレッドが待ったときに置いた記録のアドレス (DebugInfo が指す)。
    #[save(3)]
    pub record: Option<u32>,
}

/// 待たせたセクションの記録の置き場の使い方。
///
/// Windows は初めてスレッドが待つときに記録を取り、セクションの削除で返す。初期化し直しは記録を返さない (DebugInfo を記録なしの印に戻すだけ)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Records {
    /// 置き場のアドレス (初めてスレッドが待つときに取る)。
    #[save(1)]
    pool: Option<u32>,
    /// まだ一度も使っていない記録の最初の番号。
    #[save(2)]
    next: u32,
    /// 返された記録の番号 (後に返されたものから使う)。
    #[save(3)]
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
    /// - 失敗: 何も変えない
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
    /// - 失敗: 何も変えない
    pub fn give_back(&mut self, shape: Pool, address: u32) -> Result<(), Stray> {
        let slot = self.pool.and_then(|pool| shape.slot_of(Placed { pool, address })).ok_or(Stray)?;
        self.free.push(slot);
        Ok(())
    }
}
