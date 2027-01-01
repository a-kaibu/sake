//! System V の共有メモリの組: 大きさ、対応づけの数、消す印、時刻。内容は持たない。

use sake_num::len64;

use super::{Credentials, Found, Get, Ownership, Table};
use crate::errno::Errno;
use crate::userns::View;

mod control;
#[cfg(test)]
mod tests;

pub use self::control::{Command, size};

/// 作れる組の数の上限 (`SHMMNI`)。
pub const MOST_SEGMENTS: u32 = 4096;
/// 一つの組の大きさの上限 (`SHMMAX`)。
pub const LARGEST: u64 = u64::MAX - (1 << 24);
/// `shmget` の巨大ページの旗。
const HUGE: u32 = 0o4000;
/// `shmget` の、使う量を約束しない旗 (`SHM_NORESERVE`)。
const UNRESERVED: u32 = 0o10000;
/// 消す印の付いた組の権限の旗 (`SHM_DEST`)。
const DESTROYED: u16 = 0o1000;
/// 押さえた組の権限の旗 (`SHM_LOCKED`)。
const LOCKED: u16 = 0o2000;
/// 約束した量に数えない組の印 (`flags` の、権限の旗の外のビット)。
const NOT_COUNTED: u16 = 0o10000;
/// ページのバイト数。
const PAGE: u64 = 4096;

/// 組の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    /// 頼まれた大きさ。
    pub size: u64,
    /// 作った時の鍵 (`/proc/<番号>/maps` の名前)。
    pub key: u32,
    /// 作ったプロセス。
    pub maker: u32,
    /// 最後に対応づけるか外したプロセス。
    pub last: u32,
    /// 最後に対応づけた時刻。
    pub attached_time: u64,
    /// 最後に外した時刻。
    pub detached_time: u64,
    /// 最後に変えた時刻。
    pub changed_time: u64,
    /// 対応づけた範囲の数。
    pub attached: u64,
    /// `IPC_RMID` の印と、`SHM_LOCK` の印。
    pub flags: u16,
}

impl Segment {
    /// ページの境まで広げた大きさ。
    #[must_use]
    pub const fn span(&self) -> u64 {
        self.size.div_ceil(PAGE).saturating_mul(PAGE)
    }

    const fn marked(&self) -> bool {
        self.flags & DESTROYED != 0
    }
}

/// 呼んだプロセスと時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visit {
    /// プロセスの番号。
    pub process: u32,
    /// 時刻。
    pub time: u64,
}

/// 一つのプロセスの、一つの組の対応づけの変化。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// 増えた範囲の数。
    pub opened: u64,
    /// 減った範囲の数。
    pub closed: u64,
}

/// `shmget` の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// 鍵と旗。
    pub get: Get,
    /// 大きさ。
    pub size: u64,
    /// 置ける量 (機械のメモリ)。
    pub memory: u64,
}

/// `SHM_LOCK` か `SHM_UNLOCK` の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Locking {
    /// 押さえる (`SHM_LOCK`)。
    pub locked: bool,
    /// 呼んだプロセスが押さえてよい量 (`RLIMIT_MEMLOCK`) が 0 でない。
    pub lockable: bool,
}

/// `shmat` の頼む向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    /// 書く (`SHM_RDONLY` が無い)。
    pub write: bool,
    /// 実行する (`SHM_EXEC`)。
    pub execute: bool,
}

/// 対応づける組の番号と大きさと名前の鍵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attaching {
    /// ページの境まで広げた大きさ。
    pub span: u64,
    /// 作った時の鍵。
    pub key: u32,
}

/// 共有メモリの全ての組。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Segments {
    table: Table<Segment>,
}

impl Segments {
    /// `shmget`。新しく作ったら番号と、真。
    ///
    /// # 契約
    /// - 拒む: [`Table::find`] の通りと、在る組より大きい大きさと 0 か [`LARGEST`] を超える新しい大きさは EINVAL、約束するのに置ける量を超えれば ENOMEM、
    ///   巨大ページは特権があれば ENOMEM、無ければ EPERM (巨大ページは一つも用意していない)
    /// - 後: 組の番号 @test(sake-linux-core ipc::shm::tests::segments_live_until_the_last_detach)
    pub fn open(&mut self, Opening { get, size, memory }: Opening, caller: Credentials, by: Visit) -> Result<u32, Errno> {
        match self.table.find(get, caller) {
            Ok(Found::Old(id)) => {
                if size > self.table.get(id)?.object.size {
                    return Err(Errno::Invalid);
                }
                Ok(id)
            }
            Ok(Found::New) => {
                if size == 0 || size > LARGEST {
                    return Err(Errno::Invalid);
                }
                if get.flags & HUGE != 0 {
                    return Err(if caller.user.number() == 0 { Errno::NoMemory } else { Errno::NotPermitted });
                }
                if get.flags & UNRESERVED == 0 && size > memory {
                    return Err(Errno::NoMemory);
                }
                let segment = Segment { size, key: get.key, maker: by.process, last: 0, attached_time: 0, detached_time: 0, changed_time: by.time, attached: 0, flags: if get.flags & UNRESERVED == 0 { 0 } else { NOT_COUNTED } };
                self.table.insert(get, caller, segment)
            }
            Err(refused) => Err(refused),
        }
    }

    /// 組 `id` の、ページの境まで広げた大きさ。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL
    /// - 後: 大きさ @test(sake-linux-core ipc::shm::tests::segments_live_until_the_last_detach)
    pub fn span(&self, id: u32) -> Result<u64, Errno> {
        Ok(self.table.get(id)?.object.span())
    }

    /// 約束した量 (`SHM_NORESERVE` でない組の大きさの合計)。
    #[must_use]
    pub fn reserved(&self) -> u64 {
        let mut total = 0_u64;
        for entry in self.table.iter() {
            if entry.object.flags & NOT_COUNTED == 0 {
                total = total.saturating_add(entry.object.span());
            }
        }
        total
    }

    /// `shmat` の権限を確かめる。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、権限が足りなければ EACCES
    /// - 後: 対応づける大きさと鍵。何も変えない @test(sake-linux-core ipc::shm::tests::segments_live_until_the_last_detach)
    pub fn attaching(&self, id: u32, Access { write, execute }: Access, caller: Credentials) -> Result<Attaching, Errno> {
        let entry = self.table.get(id)?;
        let mut wanted = 0o444;
        if write {
            wanted |= 0o222;
        }
        if execute {
            wanted |= 0o111;
        }
        entry.permission.allows(caller, wanted)?;
        Ok(Attaching { span: entry.object.span(), key: entry.object.key })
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

    /// 一つのプロセスの対応づけの変化を組ごとに数えて、消えた組の番号を返す。
    ///
    /// # 契約
    /// - 後: 組ごとに [`Segments::changed`] と同じ @test(sake-linux-core ipc::shm::tests::segments_live_until_the_last_detach)
    pub fn settle(&mut self, changes: &[(u32, Change)], by: Visit) -> Vec<u32> {
        let mut gone = Vec::new();
        for &(id, change) in changes {
            if self.changed(id, change, by) {
                gone.push(id);
            }
        }
        gone
    }

    /// `IPC_RMID`。対応づけが無ければ組を消して真、あれば印を付けて偽。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、持ち主でも特権でもなければ EPERM
    /// - 後: 印を付けた組は鍵で引けない @test(sake-linux-core ipc::shm::tests::segments_live_until_the_last_detach)
    pub fn remove(&mut self, id: u32, caller: Credentials) -> Result<bool, Errno> {
        let entry = self.table.get_mut(id)?;
        entry.permission.governs(caller)?;
        if entry.object.attached == 0 {
            self.table.remove(id)?;
            return Ok(true);
        }
        entry.object.flags |= DESTROYED;
        entry.permission.key = super::PRIVATE;
        Ok(false)
    }

    /// `SHM_LOCK` と `SHM_UNLOCK`。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL。特権が無く、持ち主でも作った者でもないか、押さえる量が 0 なら EPERM
    /// - 後: 印を付けるか外す @test(sake-linux-core ipc::shm::tests::segments_live_until_the_last_detach)
    pub fn lock(&mut self, id: u32, Locking { locked, lockable }: Locking, caller: Credentials) -> Result<(), Errno> {
        let entry = self.table.get_mut(id)?;
        entry.permission.governs(caller)?;
        if locked && !lockable && caller.user.number() != 0 {
            return Err(Errno::NotPermitted);
        }
        if locked {
            entry.object.flags |= LOCKED;
        } else {
            entry.object.flags &= !LOCKED;
        }
        Ok(())
    }

    /// `IPC_SET`。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、持ち主でも特権でもなければ EPERM、無い利用者は EINVAL
    /// - 後: 持ち主と権限を替える @test(sake-linux-core ipc::shm::control::tests::states_round_trip_through_every_layout)
    pub fn configure(&mut self, id: u32, to: Ownership, caller: Credentials, reader: View, now: u64) -> Result<(), Errno> {
        let entry = self.table.get_mut(id)?;
        entry.permission.governs(caller)?;
        entry.permission.hand_over(to, reader)?;
        entry.object.changed_time = now;
        Ok(())
    }

    /// 組の数。
    #[must_use]
    pub fn count(&self) -> u64 {
        len64(self.table.len())
    }

    /// 一つも無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
}
