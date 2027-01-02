//! 利用者とカーネルが分け合う輪の記述子。

use super::{Access, Opened, Status, Table, Target};
use crate::interest::Interests;
use crate::{Answer, Failure, Identity, Shown};

impl Table {
    /// 空いている記述子に、`owner` の輪を開く。`exec` で閉じる。
    pub(crate) fn ring(&mut self, owner: Identity) -> Answer<(i32, u64)> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Ring(id), Opened { access: Access::ReadWrite, status: Status::default(), written: false, kept: 0 }, true)?;
        self.rings.insert(id, owner);
        // (輪の待つ要求が、開いたものの起こされたことを知るための見張り)
        self.watchers.insert(id, Interests::default());
        Ok((fd, id))
    }

    /// 開いている輪の全て。
    pub(crate) fn rings(&self) -> Vec<u64> {
        let mut ids = Vec::new();
        for id in self.rings.keys() {
            ids.push(*id);
        }
        ids
    }

    /// 輪 `id` の節の示し方。
    pub(crate) fn ring_shown(&self, id: u64) -> Answer<Shown> {
        let owner = *self.rings.get(&id).ok_or(Failure::Broken("輪が無い"))?;
        Ok(Shown::Ring { number: id, owner })
    }

    /// 見張りと輪を表から外す。開いたものの番号は種類をまたいで重ならない。
    pub(super) fn unlist(&mut self, id: u64) {
        self.watchers.remove(&id);
        self.rings.remove(&id);
    }
}
