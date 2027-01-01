//! 組の内容がいつ消えるか: 対応づけの数、`IPC_RMID`、名前空間が無くなること。

use super::{Backing, Change, DESTROYED, Segments, Visit};
use crate::errno::Errno;
use crate::ipc::{Caller, PRIVATE};

impl Segments {
    /// 組 `id` の内容の番号。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL
    /// - 後: 作るときに渡した番号 @test(sake-linux-core ipc::shm::tests::segments_live_until_the_last_detach)
    pub fn backing(&self, id: u32) -> Result<Backing, Errno> {
        Ok(self.table.get(id)?.object.backing)
    }

    /// 全ての組の内容の番号。
    pub fn backings(&self) -> impl Iterator<Item = Backing> {
        self.table.iter().map(|entry| entry.object.backing)
    }

    /// プロセスの対応づけが `change` だけ変わった。消す印の組の対応づけが無くなれば、組を消して真。
    ///
    /// # 契約
    /// - 後: 数と時刻と最後のプロセスを替える。真なら番号はもう引けない @test(sake-linux-core ipc::shm::tests::segments_live_until_the_last_detach)
    pub fn changed(&mut self, id: u32, Change { opened, closed }: Change, by: Visit) -> bool {
        let Ok(entry) = self.table.get_mut(id) else { return false };
        let segment = &mut entry.object;
        segment.attached = segment.attached.saturating_add(opened).saturating_sub(closed);
        if opened > 0 {
            segment.attached_time = by.time;
        }
        if closed > 0 {
            segment.detached_time = by.time;
        }
        if opened > 0 || closed > 0 {
            segment.last = by.process;
        }
        segment.marked() && segment.attached == 0 && self.table.remove(id).is_ok()
    }

    /// 一つのプロセスの対応づけの変化を組ごとに数えて、消えた組の内容の番号を返す。ここに無い内容の変化は数えない。
    ///
    /// # 契約
    /// - 後: 組ごとに [`Segments::changed`] と同じ @test(sake-linux-core ipc::shm::tests::segments_live_until_the_last_detach)
    pub fn settle(&mut self, changes: &[(Backing, Change)], by: Visit) -> Vec<Backing> {
        let mut gone = Vec::new();
        for &(backing, change) in changes {
            let found = self.table.numbered().find(|(_, entry)| entry.object.backing == backing).map(|(id, _)| id);
            if let Some(id) = found
                && self.changed(id, change, by)
            {
                gone.push(backing);
            }
        }
        gone
    }

    /// `IPC_RMID`。対応づけが無ければ組を消してその内容の番号、あれば印を付けて `None`。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、持ち主でも特権でもなければ EPERM
    /// - 後: 印を付けた組は鍵で引けない @test(sake-linux-core ipc::shm::tests::segments_live_until_the_last_detach)
    pub fn remove(&mut self, id: u32, caller: Caller) -> Result<Option<Backing>, Errno> {
        self.table.get(id)?.permission.governs(caller)?;
        self.discard(id)
    }

    /// 名前空間が無くなる。全ての組に `IPC_RMID` をしたのと同じにして、消えた内容の番号を返す。
    ///
    /// # 契約
    /// - 後: 対応づけの無い組は消え、あるものは最後に外すと消える @test(sake-linux-core ipc::spaces::tests::the_last_member_takes_the_segments)
    pub fn retire(&mut self) -> Vec<Backing> {
        let mut gone = Vec::new();
        self.table.retain(|entry| {
            let kept = entry.object.attached > 0;
            if kept {
                entry.object.flags |= DESTROYED;
                entry.permission.key = PRIVATE;
            } else {
                gone.push(entry.object.backing);
            }
            kept
        });
        gone
    }

    fn discard(&mut self, id: u32) -> Result<Option<Backing>, Errno> {
        let entry = self.table.get_mut(id)?;
        if entry.object.attached == 0 {
            return Ok(Some(self.table.remove(id)?.object.backing));
        }
        entry.object.flags |= DESTROYED;
        entry.permission.key = PRIVATE;
        Ok(None)
    }
}
