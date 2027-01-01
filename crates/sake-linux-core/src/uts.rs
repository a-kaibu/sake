//! 機械の名前の名前空間 (UTS) と、どのスレッドがどこに居るかの表。スレッドごとに移れる。始めのものの名前は起動のときから
//! 変わらないので持たない。

use sake_ordered::BTreeMap;

use crate::errno::Errno;
use crate::userns::places::{Place, Renumbering, inherit, renumber};

/// 一つの名前の長さの上限 (`__NEW_UTS_LEN`)。
pub const LONGEST: usize = 64;
/// 作った名前空間の、初めの nsfs の inode の番号。
const FIRST_NUMBER: u32 = 0xF000_2000;

/// 名前の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// 機械の名前 (`sethostname`)。
    Node,
    /// 領域の名前 (`setdomainname`)。
    Domain,
}

/// 二つの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Names {
    /// 機械の名前。
    pub node: Vec<u8>,
    /// 領域の名前。
    pub domain: Vec<u8>,
}

impl Names {
    /// `field` の名前。
    #[must_use]
    pub fn get(&self, field: Field) -> &[u8] {
        match field {
            Field::Node => &self.node,
            Field::Domain => &self.domain,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Space {
    owner: Place,
    names: Names,
    number: u32,
}

/// 名前の名前空間の表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hosts {
    spaces: Vec<Space>,
    members: BTreeMap<u32, usize>,
    /// 次に作る名前空間の番号の、初めの番号からの差。
    next: u32,
}

/// 親のスレッドと、写して作る子のスレッド。
pub use crate::userns::table::Fork;

/// `sethostname` の長さの欄 `asked`。
///
/// # 契約
/// - 拒む: 負か [`LONGEST`] を超えれば EINVAL @test(sake-linux-core uts::tests::names_have_at_most_sixty_four_bytes)
/// - 後: 読むバイト数
pub fn length(asked: u32) -> Result<usize, Errno> {
    match usize::try_from(asked) {
        Ok(length) if length <= LONGEST => Ok(length),
        Ok(_) | Err(_) => Err(Errno::Invalid),
    }
}

impl Hosts {
    fn space(&self, thread: u32) -> Option<&Space> {
        self.members.get(&thread).and_then(|&at| self.spaces.get(at))
    }

    /// スレッド `thread` の見る名前。始めの名前空間なら `None`。
    #[must_use]
    pub fn names(&self, thread: u32) -> Option<&Names> {
        self.space(thread).map(|space| &space.names)
    }

    /// スレッド `thread` の居る名前空間の持ち主の利用者の名前空間。
    #[must_use]
    pub fn owner(&self, thread: u32) -> Place {
        match self.space(thread) {
            Some(space) => space.owner,
            None => Place::INITIAL,
        }
    }

    /// 作った名前空間に居るなら、その nsfs の inode の番号。
    #[must_use]
    pub fn number(&self, thread: u32) -> Option<u32> {
        self.space(thread).map(|space| space.number)
    }

    /// nsfs の inode の番号が `number` の、作った名前空間の持ち主。
    #[must_use]
    pub fn owner_numbered(&self, number: u32) -> Option<Place> {
        self.spaces.iter().find(|space| space.number == number).map(|space| space.owner)
    }

    /// `thread` を、持ち主が `owner` の新しい名前空間に入れる。名前は、今の名前空間のもの (始めのものなら `initial`) を写す。
    ///
    /// # 契約
    /// - 後: 写した名前を持つ新しい名前空間に居る @test(sake-linux-core uts::tests::a_new_space_copies_the_names)
    pub fn create(&mut self, thread: u32, owner: Place, initial: Names) {
        let names = match self.names(thread) {
            Some(names) => names.clone(),
            None => initial,
        };
        let number = FIRST_NUMBER.saturating_add(self.next);
        self.next = self.next.saturating_add(1);
        self.members.insert(thread, self.spaces.len());
        self.spaces.push(Space { owner, names, number });
    }

    /// `thread` の名前空間の `field` を `name` にする。
    ///
    /// # 契約
    /// - 拒む: 始めの名前空間なら EPERM
    /// - 後: 同じ名前空間のプロセスが `name` を見る @test(sake-linux-core uts::tests::a_name_is_shared_by_the_members)
    pub fn set(&mut self, thread: u32, field: Field, name: Vec<u8>) -> Result<(), Errno> {
        let space = self.members.get(&thread).and_then(|&at| self.spaces.get_mut(at)).ok_or(Errno::NotPermitted)?;
        match field {
            Field::Node => space.names.node = name,
            Field::Domain => space.names.domain = name,
        }
        Ok(())
    }

    /// nsfs の inode の番号が `number` の、作った名前空間に `thread` を入れる。`None` は始めの名前空間。
    ///
    /// # 契約
    /// - 後: 入った名前空間の名前を見る @test(sake-linux-core uts::tests::a_joined_space_shows_its_names)
    pub fn join(&mut self, thread: u32, number: Option<u32>) {
        match number.and_then(|number| self.spaces.iter().position(|space| space.number == number)) {
            Some(at) => {
                self.members.insert(thread, at);
            }
            None => {
                self.members.remove(&thread);
            }
        }
    }

    /// `child` は `parent` の名前空間を継ぐ。
    pub fn fork(&mut self, Fork { parent, child }: Fork) {
        inherit(&mut self.members, Fork { parent, child });
    }

    /// スレッドが無くなった。
    pub fn forget(&mut self, thread: u32) {
        self.members.remove(&thread);
    }

    /// `execve` で、スレッドの番号が替わった。
    ///
    /// # 契約
    /// - 後: 名前空間はそのまま @test(sake-linux-core uts::tests::a_renumbered_thread_keeps_its_names)
    pub fn renumber(&mut self, threads: Renumbering) {
        renumber(&mut self.members, threads);
    }

    /// 作った名前空間に居るスレッド。
    pub fn members(&self) -> impl Iterator<Item = u32> {
        self.members.keys().copied()
    }
}

#[cfg(test)]
mod tests;
