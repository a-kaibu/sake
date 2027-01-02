//! 時刻の名前空間。単調な時計と起動からの時計に、名前空間ごとのずれを足して見せる。
//!
//! Linux と同じく、`unshare(CLONE_NEWTIME)` は呼んだスレッドでなく、後で作る子の名前空間を替える。子は fork と execve で
//! そこへ移り、一つでも移った後は、ずれを書けない。表はスレッドの番号で引く。

use sake_ordered::BTreeMap;

use crate::errno::Errno;
use crate::userns::places::{Place, Renumbering, renumber};
use crate::userns::table::Fork;

mod offsets;
pub use self::offsets::{Clock, Offsets, Shift, Write, Written, clock_of, parse, written};

/// 作った名前空間の、初めの nsfs の inode の番号。
const FIRST_NUMBER: u32 = 0xF000_4000;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Made {
    owner: Place,
    number: u32,
    offsets: Offsets,
    /// 移ったスレッドがある。
    entered: bool,
}

/// 時刻の名前空間の表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spaces {
    made: Vec<Made>,
    /// 今の名前空間。始めのものに居るスレッドは無い。
    current: BTreeMap<u32, usize>,
    /// 子の名前空間が今のものと違うスレッドの、子の名前空間。
    children: BTreeMap<u32, usize>,
    /// 次に作る名前空間の番号の、初めの番号からの差。
    next: u32,
}

impl Spaces {
    fn at(&self, number: u32) -> Option<usize> {
        self.made.iter().position(|made| made.number == number)
    }

    fn made(&self, at: Option<usize>) -> Option<&Made> {
        at.and_then(|at| self.made.get(at))
    }

    fn of_children(&self, thread: u32) -> Option<usize> {
        self.children.get(&thread).or_else(|| self.current.get(&thread)).copied()
    }

    /// `thread` の居る名前空間のずれ。
    #[must_use]
    pub fn offsets(&self, thread: u32) -> Offsets {
        match self.made(self.current.get(&thread).copied()) {
            Some(made) => made.offsets,
            None => Offsets::default(),
        }
    }

    /// `thread` の子の名前空間のずれ (`/proc/<番号>/timens_offsets` の内容)。
    #[must_use]
    pub fn offsets_for_children(&self, thread: u32) -> Offsets {
        match self.made(self.of_children(thread)) {
            Some(made) => made.offsets,
            None => Offsets::default(),
        }
    }

    /// `thread` の居る名前空間の番号。始めのものは `None`。
    #[must_use]
    pub fn number(&self, thread: u32) -> Option<u32> {
        self.made(self.current.get(&thread).copied()).map(|made| made.number)
    }

    /// `thread` の子の名前空間の番号。始めのものは `None`。
    #[must_use]
    pub fn number_for_children(&self, thread: u32) -> Option<u32> {
        self.made(self.of_children(thread)).map(|made| made.number)
    }

    /// nsfs の inode の番号が `number` の、作った名前空間の持ち主。
    #[must_use]
    pub fn owner_numbered(&self, number: u32) -> Option<Place> {
        self.made(self.at(number)).map(|made| made.owner)
    }

    /// `thread` の子の名前空間の持ち主。
    #[must_use]
    pub fn owner_for_children(&self, thread: u32) -> Place {
        match self.made(self.of_children(thread)) {
            Some(made) => made.owner,
            None => Place::INITIAL,
        }
    }

    /// `thread` の子を、持ち主が `owner` の新しい名前空間に入れる。ずれは今の子の名前空間のものを写す。
    ///
    /// # 契約
    /// - 後: 今の名前空間は変わらない @test(sake-linux-core timens::tests::only_children_move_to_a_new_space)
    pub fn create(&mut self, thread: u32, owner: Place) {
        let offsets = self.offsets_for_children(thread);
        let number = FIRST_NUMBER.saturating_add(self.next);
        self.next = self.next.saturating_add(1);
        self.children.insert(thread, self.made.len());
        self.made.push(Made { owner, number, offsets, entered: false });
    }

    /// `thread` の子の名前空間のずれを `offsets` にする。
    ///
    /// # 契約
    /// - 拒む: 始めの名前空間か、移ったスレッドがあれば EACCES
    /// - 後: 子の名前空間のずれは `offsets` @test(sake-linux-core timens::tests::offsets_are_set_before_anyone_enters)
    pub fn set(&mut self, thread: u32, offsets: Offsets) -> Result<(), Errno> {
        let at = self.of_children(thread).ok_or(Errno::Access)?;
        let made = self.made.get_mut(at).ok_or(Errno::Access)?;
        if made.entered {
            return Err(Errno::Access);
        }
        made.offsets = offsets;
        Ok(())
    }

    fn move_to(&mut self, thread: u32, at: Option<usize>) {
        self.children.remove(&thread);
        match at {
            Some(at) => {
                self.current.insert(thread, at);
                if let Some(made) = self.made.get_mut(at) {
                    made.entered = true;
                }
            }
            None => {
                self.current.remove(&thread);
            }
        }
    }

    /// `execve` した `thread` は、子の名前空間に移る。
    pub fn execute(&mut self, thread: u32) {
        self.move_to(thread, self.of_children(thread));
    }

    /// `setns`: `thread` と、その子の名前空間を、番号 `number` のもの (`None` は始めのもの) にする。
    pub fn join(&mut self, thread: u32, number: Option<u32>) {
        self.move_to(thread, number.and_then(|number| self.at(number)));
    }

    /// メモリを写して作った子のプロセスは、親の子の名前空間に居る。
    pub fn fork(&mut self, Fork { parent, child }: Fork) {
        self.move_to(child, self.of_children(parent));
    }

    /// メモリを分け合って作った子 (スレッドと `vfork`) は、親と同じ所に居て、子の名前空間も同じ。
    pub fn share(&mut self, Fork { parent, child }: Fork) {
        crate::userns::places::inherit(&mut self.current, Fork { parent, child });
        crate::userns::places::inherit(&mut self.children, Fork { parent, child });
    }

    /// スレッドが無くなった。
    pub fn forget(&mut self, thread: u32) {
        self.current.remove(&thread);
        self.children.remove(&thread);
    }

    /// `execve` で、スレッドの番号が替わった。
    pub fn renumber(&mut self, threads: Renumbering) {
        renumber(&mut self.current, threads);
        renumber(&mut self.children, threads);
    }
}

#[cfg(test)]
mod tests;
