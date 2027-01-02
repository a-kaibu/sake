//! 持ち主の他に中身の無い名前空間の表。作る・移る・子が継ぐだけで、見える違いは `/proc/<番号>/ns` のリンクと権限。
//! スレッドの番号で引く。`FIRST` は作る名前空間の、初めの nsfs の inode の番号。

use sake_ordered::BTreeMap;

use crate::userns::places::{Place, Renumbering, inherit, renumber};
use crate::userns::table::Fork;

/// cgroup の名前空間。sake の制御グループは根の一つだけで、`/proc/<番号>/cgroup` はどの名前空間からも `/`。
pub type Cgroups = Owned<0xF000_C000>;

/// 繋いだ所の名前空間の持ち主。繋ぎそのものはファイルの層が持つ。
pub type MountOwners = Owned<0xF000_D000>;

/// 一つの種類の名前空間の表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Owned<const FIRST: u32> {
    /// 作った順の持ち主。番号は `FIRST` からの連番。
    owners: Vec<Place>,
    /// 始めの名前空間に居るスレッドは無い。
    members: BTreeMap<u32, usize>,
}

impl<const FIRST: u32> Owned<FIRST> {
    fn numbered(at: usize) -> Option<u32> {
        u32::try_from(at).ok().and_then(|at| FIRST.checked_add(at))
    }

    fn at(&self, number: u32) -> Option<usize> {
        let at = usize::try_from(number.checked_sub(FIRST)?).ok()?;
        (at < self.owners.len()).then_some(at)
    }

    /// `thread` の居る名前空間の番号。始めのものは `None`。
    #[must_use]
    pub fn number(&self, thread: u32) -> Option<u32> {
        self.members.get(&thread).and_then(|&at| Self::numbered(at))
    }

    /// 番号 `number` の、作った名前空間の持ち主。
    #[must_use]
    pub fn owner_numbered(&self, number: u32) -> Option<Place> {
        self.at(number).and_then(|at| self.owners.get(at)).copied()
    }

    /// `thread` を、持ち主が `owner` の新しい名前空間に入れる。
    ///
    /// # 契約
    /// - 後: `thread` だけが新しい番号の名前空間に居る @test(sake-linux-core owned::tests::members_follow_their_parents)
    pub fn create(&mut self, thread: u32, owner: Place) {
        self.members.insert(thread, self.owners.len());
        self.owners.push(owner);
    }

    /// `thread` を番号 `number` の名前空間 (`None` は始めのもの) に入れる。
    pub fn join(&mut self, thread: u32, number: Option<u32>) {
        match number.and_then(|number| self.at(number)) {
            Some(at) => {
                self.members.insert(thread, at);
            }
            None => {
                self.members.remove(&thread);
            }
        }
    }

    /// 子は親と同じ名前空間に居る。
    pub fn fork(&mut self, threads: Fork) {
        inherit(&mut self.members, threads);
    }

    /// スレッドが無くなった。
    pub fn forget(&mut self, thread: u32) {
        self.members.remove(&thread);
    }

    /// `execve` で、スレッドの番号が替わった。
    pub fn renumber(&mut self, threads: Renumbering) {
        renumber(&mut self.members, threads);
    }
}

#[cfg(test)]
mod tests;
