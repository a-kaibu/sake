//! PID の名前空間。名前空間ごとに 1 から番号を振り、その名前空間と先祖の名前空間で、それぞれの番号を持つ。
//!
//! カーネルの中は始めの名前空間の番号で持ち、ゲストとの境目でだけ訳す。ゲストの渡した番号は [`Named`] で、ゲストへ出す
//! 番号は [`Shown`] で、行き来は読む側の名前空間を通す。表はスレッドの始めの名前空間の番号で引く。

use sake_ordered::BTreeMap;

use crate::errno::Errno;
use crate::userns::places::{Place, Renumbering, renumber};
use crate::userns::table::Fork;

/// 作った名前空間の、初めの nsfs の inode の番号。
const FIRST_NUMBER: u32 = 0xF000_8000;
/// 作れる深さ。
const DEEPEST: u32 = 32;

/// ゲストの渡した番号。読む側の名前空間で訳すまで、どのスレッドも指さない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Named(u32);

impl Named {
    /// ゲストの渡した値 `number`。
    #[must_use]
    pub const fn new(number: u32) -> Named {
        Named(number)
    }
}

/// ゲストへ出す番号。読む側の名前空間に居ないものは 0。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown(u32);

impl Shown {
    /// ゲストのメモリと戻り値に書く値。
    #[must_use]
    pub const fn number(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Made {
    /// 親の名前空間。始めの名前空間は `None`。
    parent: Option<usize>,
    level: u32,
    owner: Place,
    number: u32,
    /// 最後に振った番号。
    last: u32,
    /// この名前空間の番号から、始めの名前空間の番号へ。
    held: BTreeMap<u32, u32>,
    /// 始めの名前空間の番号から、この名前空間の番号へ。
    seen: BTreeMap<u32, u32>,
    /// 番号 1 が終わった。もう何も生まれない。
    dead: bool,
}

/// ある名前空間から見た番号。始めの名前空間は番号をそのまま見る。
#[derive(Clone, Copy, Debug)]
pub struct View<'a>(Option<&'a Made>);

impl View<'_> {
    /// 始めの名前空間の番号 `global` の、この名前空間での番号。
    ///
    /// # 契約
    /// - 後: 始めの名前空間からはそのまま、作った名前空間からは中で生まれたものだけが見える @test(sake-linux-core pidns::tests::numbers_are_counted_in_every_ancestor)
    #[must_use]
    pub fn shown(self, global: u32) -> Shown {
        match self.0 {
            Some(made) => match made.seen.get(&global) {
                Some(&local) => Shown(local),
                None => Shown(0),
            },
            None => Shown(global),
        }
    }

    /// ゲストの渡した番号 `named` の指すものの、始めの名前空間の番号。居なければ `None`。
    #[must_use]
    pub fn global(self, Named(local): Named) -> Option<u32> {
        match self.0 {
            Some(made) => made.held.get(&local).copied(),
            None => Some(local),
        }
    }

    /// `global` のスレッドが見えるか。
    #[must_use]
    pub fn sees(self, global: u32) -> bool {
        self.0.is_none_or(|made| made.seen.contains_key(&global))
    }
}

/// PID の名前空間の表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spaces {
    made: Vec<Made>,
    /// 居る名前空間。始めのものに居るスレッドは無い。
    current: BTreeMap<u32, usize>,
    /// 子の名前空間が居る名前空間と違うスレッドの、子の名前空間。
    children: BTreeMap<u32, usize>,
}

impl Spaces {
    fn at(&self, number: u32) -> Option<usize> {
        self.made.iter().position(|made| made.number == number)
    }

    fn made(&self, at: Option<usize>) -> Option<&Made> {
        at.and_then(|at| self.made.get(at))
    }

    fn here(&self, thread: u32) -> Option<usize> {
        self.current.get(&thread).copied()
    }

    fn of_children(&self, thread: u32) -> Option<usize> {
        self.children.get(&thread).copied().or_else(|| self.here(thread))
    }

    /// `at` が `within` かその子孫か。始めの名前空間は全ての先祖。
    fn descends(&self, at: Option<usize>, within: Option<usize>) -> bool {
        let mut step = at;
        loop {
            if step == within {
                return true;
            }
            match self.made(step) {
                Some(made) => step = made.parent,
                None => return false,
            }
        }
    }

    /// `reader` のスレッドの読む番号の見え方。
    #[must_use]
    pub fn view(&self, reader: u32) -> View<'_> {
        View(self.made(self.here(reader)))
    }

    /// `unshare(CLONE_NEWPID)`: `thread` の後の子を、持ち主が `owner` の新しい名前空間に入れる。
    ///
    /// # 契約
    /// - 拒む: 子の名前空間が居る所と違えば EINVAL、深さが上限なら ENOSPC
    /// - 後: 呼んだスレッドの居る所は変わらない @test(sake-linux-core pidns::tests::numbers_are_counted_in_every_ancestor)
    pub fn create(&mut self, thread: u32, owner: Place) -> Result<(), Errno> {
        if self.of_children(thread) != self.here(thread) {
            return Err(Errno::Invalid);
        }
        let parent = self.here(thread);
        let level = match self.made(parent) {
            Some(made) => made.level.saturating_add(1),
            None => 1,
        };
        if level > DEEPEST {
            return Err(Errno::NoSpace);
        }
        let number = FIRST_NUMBER.saturating_add(u32::try_from(self.made.len()).map_err(|_| Errno::NoSpace)?);
        self.children.insert(thread, self.made.len());
        self.made.push(Made { parent, level, owner, number, ..Made::default() });
        Ok(())
    }

    /// `thread` が新しいプロセスを作れるか。
    ///
    /// # 契約
    /// - 拒む: 子の名前空間の番号 1 が終わっていれば ENOMEM
    pub fn may_fork(&self, thread: u32) -> Result<(), Errno> {
        match self.made(self.of_children(thread)) {
            Some(made) if made.dead => Err(Errno::NoMemory),
            Some(_) | None => Ok(()),
        }
    }

    /// `thread` が新しいスレッドを作れるか。
    ///
    /// # 契約
    /// - 拒む: 子の名前空間が居る所と違えば EINVAL
    pub fn may_spawn_thread(&self, thread: u32) -> Result<(), Errno> {
        if self.of_children(thread) == self.here(thread) { Ok(()) } else { Err(Errno::Invalid) }
    }

    /// `at` とその先祖で、`global` に番号を振る。
    fn number_in(&mut self, at: Option<usize>, global: u32) {
        let mut step = at;
        while let Some(made) = step.and_then(|at| self.made.get_mut(at)) {
            made.last = made.last.saturating_add(1);
            made.held.insert(made.last, global);
            made.seen.insert(global, made.last);
            step = made.parent;
        }
    }

    /// 新しいプロセス `child` は、`parent` の子の名前空間に生まれる。
    pub fn fork(&mut self, Fork { parent, child }: Fork) {
        let at = self.of_children(parent);
        self.number_in(at, child);
        self.children.remove(&child);
        match at {
            Some(at) => {
                self.current.insert(child, at);
            }
            None => {
                self.current.remove(&child);
            }
        }
    }

    /// 新しいスレッド `child` は、`parent` と同じ名前空間に生まれる。
    pub fn spawn_thread(&mut self, Fork { parent, child }: Fork) {
        self.number_in(self.here(parent), child);
        crate::userns::places::inherit(&mut self.current, Fork { parent, child });
    }

    /// `thread` が番号 1 の名前空間の番号。番号 1 でなければ `None`。
    #[must_use]
    pub fn leads(&self, thread: u32) -> Option<u32> {
        let made = self.made(self.here(thread))?;
        (made.seen.get(&thread) == Some(&1)).then_some(made.number)
    }

    /// `thread` の居る名前空間の番号 1 の、始めの名前空間の番号。始めの名前空間に居れば `None`。
    #[must_use]
    pub fn reaper(&self, thread: u32) -> Option<u32> {
        self.made(self.here(thread))?.held.get(&1).copied()
    }

    /// 番号 1 の `thread` が終わった。中と子孫の名前空間は閉じ、そこに居るスレッド (`thread` を除く) を返す。
    pub fn close(&mut self, thread: u32) -> Vec<u32> {
        let Some(at) = self.here(thread) else { return Vec::new() };
        let mut inside = Vec::new();
        for (&other, &held) in &self.current {
            if other != thread && self.descends(Some(held), Some(at)) {
                inside.push(other);
            }
        }
        for each in 0..self.made.len() {
            if self.descends(Some(each), Some(at))
                && let Some(made) = self.made.get_mut(each)
            {
                made.dead = true;
            }
        }
        inside
    }

    /// `thread` の居る名前空間の番号。始めのものは `None`。
    #[must_use]
    pub fn number(&self, thread: u32) -> Option<u32> {
        self.made(self.here(thread)).map(|made| made.number)
    }

    /// `ns/pid_for_children` の指す番号。作った名前空間に番号 1 が生まれる前は、指すものが無い。
    ///
    /// # 契約
    /// - 拒む: 番号 1 が生まれていなければ ENOENT
    pub fn number_for_children(&self, thread: u32) -> Result<Option<u32>, Errno> {
        match self.made(self.of_children(thread)) {
            Some(made) if made.last == 0 => Err(Errno::NoEntry),
            Some(made) => Ok(Some(made.number)),
            None => Ok(None),
        }
    }

    /// nsfs の inode の番号が `number` の、作った名前空間の持ち主。
    #[must_use]
    pub fn owner_numbered(&self, number: u32) -> Option<Place> {
        self.made(self.at(number)).map(|made| made.owner)
    }

    /// `setns`: `thread` の子の名前空間を、番号 `number` のもの (`None` は始めのもの) にする。
    ///
    /// # 契約
    /// - 拒む: 居る名前空間かその子孫でなければ EINVAL
    pub fn join(&mut self, thread: u32, number: Option<u32>) -> Result<(), Errno> {
        let at = match number {
            Some(number) => Some(self.at(number).ok_or(Errno::Invalid)?),
            None => None,
        };
        if !self.descends(at, self.here(thread)) {
            return Err(Errno::Invalid);
        }
        match at {
            Some(at) if self.here(thread) != Some(at) => {
                self.children.insert(thread, at);
            }
            Some(_) | None => {
                self.children.remove(&thread);
            }
        }
        Ok(())
    }

    /// スレッドが無くなった。番号の対応は、グループやセッションの番号として残る。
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
