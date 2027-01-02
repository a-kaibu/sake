//! 名前空間を作ること、入ること、辿ること。

use crate::errno::Errno;
use crate::namespace::PidSpace;
use crate::userns::places::Place;
use crate::userns::table::Fork;

use super::{DEEPEST, FIRST_NUMBER, Made, Spaces};

/// [`Spaces::parent_seen`] の問い。
#[derive(Clone, Copy, Debug)]
pub struct ParentAsked {
    /// 問うスレッド。
    pub reader: u32,
    /// 問われた名前空間の番号。
    pub number: u32,
}

impl Spaces {
    /// `thread` が `unshare` か `clone` で新しい名前空間を作れるか。
    ///
    /// # 契約
    /// - 拒む: 子の名前空間が居る所と違えば EINVAL、深さが上限なら ENOSPC
    pub fn may_create(&self, thread: u32) -> Result<(), Errno> {
        if self.of_children(thread) != self.here(thread) {
            return Err(Errno::Invalid);
        }
        match self.made(self.here(thread)) {
            Some(made) if made.level >= DEEPEST => Err(Errno::NoSpace),
            Some(_) | None => Ok(()),
        }
    }

    /// `unshare(CLONE_NEWPID)`: `thread` の後の子を、持ち主が `owner` の新しい名前空間に入れる。
    ///
    /// # 契約
    /// - 拒む: [`Spaces::may_create`] の通り
    /// - 後: 呼んだスレッドの居る所は変わらない @test(sake-linux-core pidns::tests::numbers_are_counted_in_every_ancestor)
    pub fn create(&mut self, thread: u32, owner: Place) -> Result<(), Errno> {
        self.may_create(thread)?;
        let parent = self.here(thread);
        let level = match self.made(parent) {
            Some(made) => made.level.saturating_add(1),
            None => 1,
        };
        let number = FIRST_NUMBER.saturating_add(u32::try_from(self.made.len()).map_err(|_| Errno::NoSpace)?);
        self.children.insert(thread, self.made.len());
        self.made.push(Made { parent, level, owner, number, ..Made::default() });
        Ok(())
    }

    /// `clone(CLONE_NEWPID)`: 子を、持ち主が `owner` の新しい名前空間の番号 1 にする。親の子の名前空間は変わらない。
    ///
    /// # 契約
    /// - 拒む: [`Spaces::may_create`] の通りで、何も変えない
    /// - 後: 子は番号 1 で、親の後の子は親の名前空間に生まれる @test(sake-linux-core pidns::tests::a_cloned_namespace_leaves_the_parent_alone)
    pub fn fork_apart(&mut self, born: Fork, owner: Place) -> Result<(), Errno> {
        self.create(born.parent, owner)?;
        self.fork(born);
        self.children.remove(&born.parent);
        Ok(())
    }

    /// `thread` の居る名前空間の持ち主を `owner` にする (同じ `clone` で作る利用者の名前空間のもの)。
    pub fn adopt_owner(&mut self, thread: u32, owner: Place) {
        if let Some(made) = self.here(thread).and_then(|at| self.made.get_mut(at)) {
            made.owner = owner;
        }
    }

    fn joinable(&self, thread: u32, number: Option<u32>) -> Result<Option<usize>, Errno> {
        let at = match number {
            Some(number) => Some(self.at(number).ok_or(Errno::Invalid)?),
            None => None,
        };
        if self.descends(at, self.here(thread)) { Ok(at) } else { Err(Errno::Invalid) }
    }

    /// `thread` が番号 `number` の名前空間に `setns` で入れるか。
    ///
    /// # 契約
    /// - 拒む: 居る名前空間かその子孫でなければ EINVAL
    pub fn may_join(&self, thread: u32, number: Option<u32>) -> Result<(), Errno> {
        self.joinable(thread, number).map(|_| ())
    }

    /// `setns`: `thread` の子の名前空間を、番号 `number` のもの (`None` は始めのもの) にする。
    ///
    /// # 契約
    /// - 拒む: [`Spaces::may_join`] の通り
    pub fn join(&mut self, thread: u32, number: Option<u32>) -> Result<(), Errno> {
        let at = self.joinable(thread, number)?;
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

    /// 番号 `number` の名前空間の親を、`reader` に見せるなら返す。
    ///
    /// # 契約
    /// - 後: 親が `reader` の居る名前空間かその子孫のときだけ見せる @test(sake-linux-core pidns::tests::a_cloned_namespace_leaves_the_parent_alone)
    #[must_use]
    pub fn parent_seen(&self, ParentAsked { reader, number }: ParentAsked) -> Option<PidSpace> {
        let parent = self.made(Some(self.at(number)?))?.parent;
        self.descends(parent, self.here(reader)).then(|| match self.made(parent) {
            Some(made) => PidSpace::Made(made.number),
            None => PidSpace::Initial,
        })
    }
}
