//! 利用者の名前空間と、どのプロセスがどこに居るかの表。他の名前空間の持ち主として指すのは [`super::places`]。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use super::{Global, Ids, Mapping, Setgroups, Target, View, Writer, map, setgroups_change, setgroups_word};
use crate::errno::Errno;

/// 作った名前空間の、初めの nsfs の inode の番号。
const FIRST_NUMBER: u32 = 0xF000_1000;

/// 利用者とグループ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 利用者 (`uid_map`)。
    User,
    /// グループ (`gid_map`)。
    Group,
}

/// 実効の利用者とグループ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Credentials {
    /// 利用者。
    pub user: Global,
    /// グループ。
    pub group: Global,
}

/// 親のプロセスと、写して作る子のプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fork {
    /// 親。
    pub parent: u32,
    /// 子。
    pub child: u32,
}

/// 対応のファイルに触れるプロセスと、ファイルの持ち主のプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touching {
    /// 読み書きするプロセス。
    pub actor: u32,
    /// `/proc/<番号>` のプロセス。
    pub target: u32,
}

/// 作った名前空間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Space {
    /// 親。`None` は始めの名前空間。
    pub(super) parent: Option<usize>,
    pub(super) owner: Global,
    users: Option<Mapping>,
    groups: Option<Mapping>,
    setgroups: bool,
    creator_capable: bool,
    level: u32,
    pub(super) number: u32,
}

/// 作った名前空間に居るプロセス。始めの名前空間に居るものは表に無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Member {
    space: usize,
    /// その名前空間の権限を全て持つか (作った後、番号 0 でなく `execve` すると失う)。
    capable: bool,
}

/// 利用者の名前空間の表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Users {
    pub(super) spaces: Vec<Space>,
    members: BTreeMap<u32, Member>,
    /// 作った名前空間の数。
    made: u32,
}

impl Users {
    /// プロセス `process` の居る名前空間。始めのものは `None`。
    pub(super) fn space_of(&self, process: u32) -> Option<usize> {
        self.members.get(&process).map(|member| member.space)
    }

    pub(super) fn space(&self, at: Option<usize>) -> Option<&Space> {
        at.and_then(|at| self.spaces.get(at))
    }

    /// 深さ。始めの名前空間は 0。
    pub(super) fn level(&self, at: Option<usize>) -> u32 {
        self.space(at).map(|space| space.level).absent(Absent::NotFound, 0)
    }

    /// 名前空間 `at` が `setgroups` を許すか。始めの名前空間は許す。
    fn open(&self, at: Option<usize>) -> bool {
        self.space(at).map(|space| space.setgroups).absent(Absent::NotFound, true)
    }

    /// 名前空間 `at` の `side` の対応。
    fn ids_of(&self, at: Option<usize>, side: Side) -> Ids {
        match self.space(at) {
            None => Ids::Initial,
            Some(space) => Ids::Mapped(match side {
                Side::User => space.users,
                Side::Group => space.groups,
            }),
        }
    }

    /// プロセス `process` から見た `side` の番号の対応。
    #[must_use]
    pub fn ids(&self, process: u32, side: Side) -> Ids {
        self.ids_of(self.space_of(process), side)
    }

    /// 作った名前空間に居るプロセス。
    pub fn members(&self) -> impl Iterator<Item = u32> {
        self.members.keys().copied()
    }

    /// プロセス `process` から見た利用者とグループの対応。
    #[must_use]
    pub fn view(&self, process: u32) -> View {
        View { users: self.ids(process, Side::User), groups: self.ids(process, Side::Group) }
    }

    /// 作った名前空間に居るなら、その nsfs の inode の番号。
    #[must_use]
    pub fn number(&self, process: u32) -> Option<u32> {
        self.space(self.space_of(process)).map(|space| space.number)
    }

    /// 作った名前空間に居て、その権限を全て持つか。
    #[must_use]
    pub fn capable(&self, process: u32) -> bool {
        self.members.get(&process).is_some_and(|member| member.capable)
    }

    /// プロセス `process` の権限が、ファイルの許しを越えられる持ち主。
    ///
    /// # 契約
    /// - 後: 名前空間の権限を持ち、利用者とグループの対応があるときだけ、その指す始めの番号 @test(sake-linux-core userns::tests::only_mapped_owners_are_overridden)
    #[must_use]
    pub fn overridden(&self, process: u32) -> Option<Credentials> {
        let member = self.members.get(&process).filter(|member| member.capable)?;
        let space = self.spaces.get(member.space)?;
        Some(Credentials { user: space.users?.outside, group: space.groups?.outside })
    }

    /// `process` が、名前空間 `target` の権限を持つか (Linux の `cap_capable`)。
    pub(super) fn has_capability(&self, process: u32, user: Global, target: Option<usize>) -> bool {
        let own = self.space_of(process);
        let level = |at: Option<usize>| self.level(at);
        let mut at = target;
        loop {
            if at == own {
                return if own.is_none() { user.number() == 0 } else { self.capable(process) };
            }
            let Some(space) = self.space(at) else { return false };
            if space.level <= level(own) {
                return false;
            }
            if space.parent == own && space.owner == user {
                return true;
            }
            at = space.parent;
        }
    }

    /// `process` を新しい名前空間に入れる (`unshare(CLONE_NEWUSER)` と `clone`)。
    ///
    /// # 契約
    /// - 拒む: 今の利用者かグループに対応が無ければ EPERM、深さの上限を超えれば ENOSPC
    /// - 後: 対応の無い新しい名前空間に居て、その権限を全て持つ @test(sake-linux-core userns::tests::a_new_space_is_empty_and_capable)
    pub fn create(&mut self, process: u32, own: Credentials) -> Result<(), Errno> {
        self.may_create(process, own)?;
        let parent = self.space_of(process);
        let level = self.level(parent);
        let creator_capable = if parent.is_none() { own.user.number() == 0 } else { self.capable(process) };
        let setgroups = self.open(parent);
        let number = FIRST_NUMBER.saturating_add(self.made);
        self.made = self.made.saturating_add(1);
        let at = self.spaces.len();
        self.spaces.push(Space { parent, owner: own.user, users: None, groups: None, setgroups, creator_capable, level: level.saturating_add(1), number });
        self.members.insert(process, Member { space: at, capable: true });
        Ok(())
    }

    /// `process` を名前空間 `place` に入れる (`setns`)。入ってよいかは呼ぶ側が確かめる。
    ///
    /// # 契約
    /// - 後: 入った名前空間の権限を全て持つ @test(sake-linux-core userns::tests::a_joined_space_is_capable)
    pub fn join(&mut self, process: u32, place: super::places::Place) {
        match place.space() {
            Some(space) => {
                self.members.insert(process, Member { space, capable: true });
            }
            None => {
                self.members.remove(&process);
            }
        }
    }

    /// `child` は `parent` の名前空間と権限を継ぐ。
    pub fn fork(&mut self, Fork { parent, child }: Fork) {
        super::places::inherit(&mut self.members, Fork { parent, child });
    }

    /// プロセスが無くなった。
    pub fn forget(&mut self, process: u32) {
        self.members.remove(&process);
    }

    /// `process` が利用者 `user` で `execve` した。
    ///
    /// # 契約
    /// - 後: 名前空間の中の番号が 0 でなければ権限を持たない @test(sake-linux-core userns::tests::execution_keeps_capabilities_only_for_root)
    pub fn execute(&mut self, process: u32, user: Global) {
        let root = self.ids(process, Side::User).inside(user) == Some(0);
        if let Some(member) = self.members.get_mut(&process) {
            member.capable = member.capable && root;
        }
    }

    /// `writer` が、プロセス `target` の名前空間の対応を書く。
    ///
    /// # 契約
    /// - 拒む: 始めの名前空間なら EPERM、他は [`map`] の通り
    /// - 後: 対応を書く @test(sake-linux-core userns::tests::an_accepted_map_points_into_the_parent)
    pub fn write_map(&mut self, Touching { actor: writer, target }: Touching, own: Credentials, side: Side, text: &[u8]) -> Result<(), Errno> {
        let Some(at) = self.space_of(target) else { return Err(Errno::NotPermitted) };
        let Some(space) = self.spaces.get(at).copied() else { return Err(Errno::NotPermitted) };
        let near = self.space_of(writer);
        let held = match side {
            Side::User => space.users,
            Side::Group => space.groups,
        };
        let asked = Writer {
            administers: self.has_capability(writer, own.user, Some(at)),
            near: near == Some(at) || near == space.parent,
            over_parent: self.has_capability(writer, own.user, space.parent),
            own: match side {
                Side::User => own.user,
                Side::Group => own.group,
            },
            user: own.user,
        };
        let wanted = Target {
            unwritten: held.is_none(),
            owner: space.owner,
            parent: self.ids_of(space.parent, side),
            setgroups_open: side == Side::Group && space.setgroups,
            creator_capable: space.creator_capable,
        };
        let made = map(text, asked, wanted)?;
        if let Some(space) = self.spaces.get_mut(at) {
            match side {
                Side::User => space.users = Some(made),
                Side::Group => space.groups = Some(made),
            }
        }
        Ok(())
    }

    /// `writer` が、プロセス `target` の名前空間の `setgroups` を書く。
    ///
    /// # 契約
    /// - 拒む: 権限が無ければ EPERM、他は [`setgroups_word`] と [`setgroups_change`] の通り
    /// - 後: 許しを書く @test(sake-linux-core userns::tests::setgroups_only_closes_before_the_group_map)
    pub fn write_setgroups(&mut self, Touching { actor: writer, target }: Touching, own: Credentials, text: &[u8]) -> Result<(), Errno> {
        let at = self.space_of(target);
        if !self.has_capability(writer, own.user, at) {
            return Err(Errno::NotPermitted);
        }
        let wanted = setgroups_word(text)?;
        let Some(space) = at.and_then(|at| self.spaces.get_mut(at)) else { return if wanted { Ok(()) } else { Err(Errno::NotPermitted) } };
        space.setgroups = setgroups_change(Setgroups { allowed: space.setgroups, groups_written: space.groups.is_some() }, wanted)?;
        Ok(())
    }

    /// プロセスの名前空間が `setgroups` を許すか。
    #[must_use]
    pub fn allows_setgroups(&self, process: u32) -> bool {
        self.open(self.space_of(process))
    }

    /// `reader` が読む、プロセス `target` の `side` の対応の表の内容。
    ///
    /// # 契約
    /// - 後: 同じ名前空間を読むなら、外の番号は親から見たもの @test(sake-linux-core userns::tests::a_map_is_read_from_the_parent_side)
    #[must_use]
    pub fn read_map(&self, Touching { actor: reader, target }: Touching, side: Side) -> Vec<u8> {
        let at = self.space_of(target);
        let Some(space) = self.space(at) else { return super::INITIAL_MAP.to_vec() };
        let mut from = self.space_of(reader);
        if from == at {
            from = space.parent;
        }
        let held = match side {
            Side::User => space.users,
            Side::Group => space.groups,
        };
        super::map_line(held, self.ids_of(from, side))
    }
}
