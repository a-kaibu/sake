//! System V IPC の共通の判断: 鍵と番号の表、持ち主と権限。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::errno::Errno;

pub mod msg;
#[cfg(test)]
mod tests;

/// いつも新しく作る鍵 (`IPC_PRIVATE`)。
pub const PRIVATE: u32 = 0;
/// 無ければ作る (`IPC_CREAT`)。
const CREATE: u32 = 0o1000;
/// 在れば断る (`IPC_EXCL`、`IPC_CREAT` と一緒)。
const EXCLUSIVE: u32 = 0o2000;
/// 番号の下の、表の場所の幅 (`IPCMNI_SHIFT`)。
const PLACE_BITS: u32 = 15;
/// 表の場所の数。
const PLACES: u32 = 1 << PLACE_BITS;

/// 呼んだプロセスの実効の利用者とグループ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Credentials {
    /// 利用者。
    pub user: u32,
    /// グループ。
    pub group: u32,
}

impl Credentials {
    /// 権限によらず読み書きできる (`CAP_IPC_OWNER`)。
    const fn privileged(self) -> bool {
        self.user == 0
    }
}

/// `ipc_perm`: 鍵、持ち主、作った者、権限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permission {
    /// 鍵。
    pub key: u32,
    /// 持ち主。
    pub owner: Credentials,
    /// 作った者。
    pub creator: Credentials,
    /// 権限の下の 9 ビット。
    pub mode: u16,
}

/// 頼む向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// 読む。
    Read,
    /// 書く。
    Write,
}

impl Permission {
    /// `bits` (`rwx` を三組) の頼む権限が、`caller` にあるか (`ipcperms`)。
    ///
    /// # 契約
    /// - 拒む: 持ち主か作った者なら上の組、同じグループなら中の組、他は下の組に足りなければ EACCES。特権があれば通る
    /// - 後: 足りれば `()` @test(sake-linux-core ipc::tests::permission_follows_the_class)
    pub fn allows(&self, caller: Credentials, bits: u32) -> Result<(), Errno> {
        let requested = (bits >> 6 | bits >> 3 | bits) & 7;
        let mode = u32::from(self.mode);
        let granted = if caller.user == self.owner.user || caller.user == self.creator.user {
            mode >> 6
        } else if caller.group == self.owner.group || caller.group == self.creator.group {
            mode >> 3
        } else {
            mode
        };
        if requested & !granted != 0 && !caller.privileged() { Err(Errno::Access) } else { Ok(()) }
    }

    /// `want` の権限があるか。
    ///
    /// # 契約
    /// - 拒む: 無ければ EACCES
    /// - 後: 読みは 0o444、書きは 0o222 を頼むのと同じ @test(sake-linux-core ipc::tests::permission_follows_the_class)
    pub fn check(&self, caller: Credentials, want: Want) -> Result<(), Errno> {
        self.allows(caller, match want {
            Want::Read => 0o444,
            Want::Write => 0o222,
        })
    }

    /// 持ち主を変えるか消してよいか。
    ///
    /// # 契約
    /// - 拒む: 持ち主でも作った者でも特権でもなければ EPERM
    /// - 後: よければ `()` @test(sake-linux-core ipc::tests::permission_follows_the_class)
    pub const fn governs(&self, caller: Credentials) -> Result<(), Errno> {
        if caller.user == self.owner.user || caller.user == self.creator.user || caller.privileged() { Ok(()) } else { Err(Errno::NotPermitted) }
    }
}

/// 表の一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry<T> {
    /// 鍵と権限。
    pub permission: Permission,
    /// 中身。
    pub object: T,
}

/// 番号で引く表。番号は、下の 15 ビットが場所で、上が使い回した回数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table<T> {
    entries: BTreeMap<u32, (u32, Entry<T>)>,
    /// 次に使い始める場所。
    next: u32,
    /// 場所が一巡した回数。
    round: u32,
}

impl<T> Default for Table<T> {
    fn default() -> Table<T> {
        Table { entries: BTreeMap::new(), next: 0, round: 0 }
    }
}

/// `xxxget` の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Get {
    /// 鍵。
    pub key: u32,
    /// 作り方と権限の旗。
    pub flags: u32,
    /// 作れる数の上限。
    pub most: u32,
}

/// `xxxget` の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// 在った番号。
    Old(u32),
    /// 作る。
    New,
}

impl<T> Table<T> {
    /// `get` の鍵の番号を探すか、作るかを決める。
    ///
    /// # 契約
    /// - 拒む: 無くて `IPC_CREAT` が無ければ ENOENT、在って `IPC_CREAT` と `IPC_EXCL` なら EEXIST、権限が足りなければ EACCES、一杯なら ENOSPC
    /// - 後: 在る番号か、作ること @test(sake-linux-core ipc::tests::keys_name_one_object)
    pub fn find(&self, Get { key, flags, most }: Get, caller: Credentials) -> Result<Found, Errno> {
        if key != PRIVATE {
            for (&place, (round, entry)) in &self.entries {
                if entry.permission.key == key {
                    if flags & CREATE != 0 && flags & EXCLUSIVE != 0 {
                        return Err(Errno::Exists);
                    }
                    entry.permission.allows(caller, flags)?;
                    return Ok(Found::Old(identifier(*round, place)));
                }
            }
            if flags & CREATE == 0 {
                return Err(Errno::NoEntry);
            }
        }
        if self.entries.len() >= sake_num::host_len(most.min(PLACES)) { Err(Errno::NoSpace) } else { Ok(Found::New) }
    }

    /// `caller` の持つ `object` を、`get` の鍵と権限で置いて、番号を返す。
    ///
    /// # 契約
    /// - 拒む: 空いた場所が無ければ ENOSPC
    /// - 後: [`Table::get`] で引ける、今までと違う番号 @test(sake-linux-core ipc::tests::keys_name_one_object)
    pub fn insert(&mut self, Get { key, flags, .. }: Get, caller: Credentials, object: T) -> Result<u32, Errno> {
        for _ in 0..PLACES {
            let place = self.next;
            let round = self.round;
            self.next = self.next.wrapping_add(1) % PLACES;
            if self.next == 0 {
                self.round = self.round.wrapping_add(1) % 65_536;
            }
            if !self.entries.contains_key(&place) {
                let mode = u16::try_from(flags & 0o777).map_err(|_| Errno::Invalid)?;
                let permission = Permission { key, owner: caller, creator: caller, mode };
                self.entries.insert(place, (round, Entry { permission, object }));
                return Ok(identifier(round, place));
            }
        }
        Err(Errno::NoSpace)
    }

    /// 番号 `id` のもの。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL
    /// - 後: 置いたもの @test(sake-linux-core ipc::tests::keys_name_one_object)
    pub fn get(&self, id: u32) -> Result<&Entry<T>, Errno> {
        match self.entries.get(&(id % PLACES)) {
            Some((round, entry)) if identifier(*round, id % PLACES) == id => Ok(entry),
            Some(_) | None => Err(Errno::Invalid),
        }
    }

    /// 番号 `id` のものを書き換える。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL
    /// - 後: 置いたもの @test(sake-linux-core ipc::tests::keys_name_one_object)
    pub fn get_mut(&mut self, id: u32) -> Result<&mut Entry<T>, Errno> {
        match self.entries.get_mut(&(id % PLACES)) {
            Some((round, entry)) if identifier(*round, id % PLACES) == id => Ok(entry),
            Some(_) | None => Err(Errno::Invalid),
        }
    }

    /// 番号 `id` のものを消す。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL
    /// - 後: 同じ番号は引けない @test(sake-linux-core ipc::tests::keys_name_one_object)
    pub fn remove(&mut self, id: u32) -> Result<Entry<T>, Errno> {
        self.get(id)?;
        self.entries.remove(&(id % PLACES)).map(|(_, entry)| entry).ok_or(Errno::Invalid)
    }

    /// 場所 `place` (番号の下の 15 ビットだけを見る) にあるものと、その番号。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL
    /// - 後: 番号と中身 @test(sake-linux-core ipc::tests::keys_name_one_object)
    pub fn at(&self, place: u32) -> Result<(u32, &Entry<T>), Errno> {
        let place = place % PLACES;
        self.entries.get(&place).map(|(round, entry)| (identifier(*round, place), entry)).ok_or(Errno::Invalid)
    }

    /// 使っている場所のうち一番後ろ。一つも無ければ 0。
    #[must_use]
    pub fn highest(&self) -> u32 {
        self.entries.keys().next_back().copied().absent(Absent::Empty, 0)
    }

    /// 在るもの全て。
    pub fn iter(&self) -> impl Iterator<Item = &Entry<T>> {
        self.entries.values().map(|(_, entry)| entry)
    }

    /// 在る数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 一つも無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// 使い回した回数と場所からの番号。
const fn identifier(round: u32, place: u32) -> u32 {
    round << PLACE_BITS | place
}
