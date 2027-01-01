//! IPC の名前空間と、どのスレッドがどこに居るかの表。スレッドごとに移れるので、スレッドの番号で引く。

use sake_ordered::BTreeMap;

use super::Namespace;
use super::shm::{Backing, Change, Visit};
use crate::userns::places::{Place, inherit};
use crate::userns::table::Fork;

/// 作った名前空間の、初めの nsfs の inode の番号。
const FIRST_NUMBER: u32 = 0xF000_3000;

/// 作った名前空間。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Made {
    owner: Place,
    number: u32,
    namespace: Namespace,
}

/// `execve` で替わるスレッドの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Renumbering {
    /// 替わる前の番号。
    pub from: u32,
    /// 替わった後の番号。
    pub to: u32,
}

/// IPC の名前空間の表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spaces {
    initial: Namespace,
    made: Vec<Made>,
    members: BTreeMap<u32, usize>,
    /// 次に作る名前空間の番号の、初めの番号からの差。
    next: u32,
    /// 次に作る共有メモリの内容の番号。
    backings: u64,
}

impl Spaces {
    fn made(&self, thread: u32) -> Option<&Made> {
        self.members.get(&thread).and_then(|&at| self.made.get(at))
    }

    /// スレッド `thread` の居る名前空間。
    #[must_use]
    pub fn of(&self, thread: u32) -> &Namespace {
        match self.made(thread) {
            Some(made) => &made.namespace,
            None => &self.initial,
        }
    }

    /// [`Spaces::of`] を書き換える。
    pub fn of_mut(&mut self, thread: u32) -> &mut Namespace {
        match self.members.get(&thread).and_then(|&at| self.made.get_mut(at)) {
            Some(made) => &mut made.namespace,
            None => &mut self.initial,
        }
    }

    /// 共有メモリを作るときに渡す、まだ使っていない内容の番号。
    pub const fn next_backing(&mut self) -> Backing {
        let backing = Backing(self.backings);
        self.backings = self.backings.saturating_add(1);
        backing
    }

    /// `thread` の居る名前空間の持ち主の利用者の名前空間。
    #[must_use]
    pub fn owner(&self, thread: u32) -> Place {
        match self.made(thread) {
            Some(made) => made.owner,
            None => Place::INITIAL,
        }
    }

    /// 作った名前空間に居るなら、その nsfs の inode の番号。
    #[must_use]
    pub fn number(&self, thread: u32) -> Option<u32> {
        self.made(thread).map(|made| made.number)
    }

    /// nsfs の inode の番号が `number` の、作った名前空間の持ち主。
    #[must_use]
    pub fn owner_numbered(&self, number: u32) -> Option<Place> {
        self.made.iter().find(|made| made.number == number).map(|made| made.owner)
    }

    /// `thread` を、持ち主が `owner` の空の新しい名前空間に移す。消えた共有メモリの内容の番号を返す。
    ///
    /// # 契約
    /// - 後: 鍵も番号も何も無い名前空間に居る @test(sake-linux-core ipc::spaces::tests::a_new_space_is_empty)
    pub fn create(&mut self, thread: u32, owner: Place) -> Vec<Backing> {
        let gone = self.leave(thread);
        let number = FIRST_NUMBER.saturating_add(self.next);
        self.next = self.next.saturating_add(1);
        self.members.insert(thread, self.made.len());
        self.made.push(Made { owner, number, namespace: Namespace::default() });
        gone
    }

    /// 新しいスレッド `child` は `parent` の名前空間に居る。
    pub fn fork(&mut self, Fork { parent, child }: Fork) {
        inherit(&mut self.members, Fork { parent, child });
    }

    /// `execve` で、スレッドの番号が替わった。
    pub fn renumber(&mut self, Renumbering { from, to }: Renumbering) {
        match self.members.remove(&from) {
            Some(at) => self.members.insert(to, at),
            None => self.members.remove(&to),
        };
    }

    /// `thread` が名前空間から居なくなる。最後の一つなら名前空間は無くなり、消えた共有メモリの内容の番号を返す。
    ///
    /// # 契約
    /// - 後: 対応づけの残る組は、最後に外すまで残る @test(sake-linux-core ipc::spaces::tests::the_last_member_takes_the_segments)
    pub fn leave(&mut self, thread: u32) -> Vec<Backing> {
        let Some(at) = self.members.remove(&thread) else { return Vec::new() };
        if self.members.values().any(|&other| other == at) {
            return Vec::new();
        }
        let Some(made) = self.made.get_mut(at) else { return Vec::new() };
        made.namespace.messages = super::msg::Queues::default();
        made.namespace.semaphores = super::sem::Queues::default();
        made.namespace.segments.retire()
    }

    fn all(&mut self) -> impl Iterator<Item = &mut Namespace> {
        std::iter::once(&mut self.initial).chain(self.made.iter_mut().map(|made| &mut made.namespace))
    }

    /// スレッド `thread` は、どの名前空間でも何も待たない。
    pub fn forget_waiting(&mut self, thread: u32) {
        for namespace in self.all() {
            namespace.forget(thread);
        }
    }

    /// プロセス `process` の、どの名前空間のセマフォの操作も戻す。
    pub fn exit_semaphores(&mut self, process: u32, now: u64) {
        for namespace in self.all() {
            namespace.semaphores.exit(process, now);
        }
    }

    /// どの名前空間の共有メモリも数えた、約束した量。
    #[must_use]
    pub fn reserved(&self) -> u64 {
        let made = self.made.iter().map(|made| made.namespace.segments.reserved());
        made.fold(self.initial.segments.reserved(), u64::saturating_add)
    }

    /// 対応づけの変化を数えて、消えた共有メモリの内容の番号を返す。
    pub fn settle(&mut self, changes: &[(Backing, Change)], by: Visit) -> Vec<Backing> {
        let mut gone = Vec::new();
        for namespace in self.all() {
            gone.extend(namespace.segments.settle(changes, by));
        }
        gone
    }
}

#[cfg(test)]
mod tests;
