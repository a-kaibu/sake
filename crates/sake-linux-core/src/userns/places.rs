//! 利用者の名前空間の一つを指す値と、そこへの権限。他の種類の名前空間の持ち主になる。

use sake_ordered::BTreeMap;

use super::table::{Credentials, Fork, Side, Users};
use super::Global;
use crate::errno::Errno;

/// 作れる深さ。
const DEEPEST: u32 = 32;

/// 利用者の名前空間の一つ。始めのものは [`Place::INITIAL`]。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place(Option<usize>);

impl Place {
    /// 表の中の位置。始めの名前空間は `None`。
    pub(super) const fn space(self) -> Option<usize> {
        self.0
    }
}

impl Place {
    /// 起動のときからある名前空間。
    pub const INITIAL: Place = Place(None);
}

/// `execve` で替わるスレッドの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Renumbering {
    /// 替わる前の番号。
    pub from: u32,
    /// 替わった後の番号。
    pub to: u32,
}

/// 番号の替わったスレッドの所属を移す。替わる前のものが表に無ければ、替わった後の番号も始めの名前空間に居る。
pub(crate) fn renumber<T>(members: &mut BTreeMap<u32, T>, Renumbering { from, to }: Renumbering) {
    match members.remove(&from) {
        Some(held) => members.insert(to, held),
        None => members.remove(&to),
    };
}

/// `child` を `parent` と同じ名前空間にする。`parent` が始めのものに居れば、`child` も表に無い。
pub(crate) fn inherit<T: Copy>(members: &mut BTreeMap<u32, T>, Fork { parent, child }: Fork) {
    match members.get(&parent).copied() {
        Some(member) => members.insert(child, member),
        None => members.remove(&child),
    };
}

/// 権限を問う者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asker {
    /// プロセスの番号。
    pub process: u32,
    /// 実効の利用者。
    pub user: Global,
}

/// 追う側の権限が、追われる側にどこまで届くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    /// 同じ名前空間に居て、追う側の権限の集まりが、追われる側のものを含む。
    pub peer: bool,
    /// 追われる側の名前空間で CAP_SYS_PTRACE を持つ。
    pub capable: bool,
}

impl Reach {
    /// 権限の面で追えるか (Linux の `cap_ptrace_access_check`)。
    ///
    /// # 契約
    /// - 後: 相手の権限を含むか、相手の名前空間の権限を持つ @test(sake-linux-core ptrace::tests::only_the_same_identity_attaches)
    #[must_use]
    pub const fn covers(self) -> bool {
        self.peer || self.capable
    }
}

impl Users {
    /// `tracer` の権限が、プロセス `target` に届く様子。
    ///
    /// # 契約
    /// - 後: 親の名前空間の持ち主は届き、子の名前空間から親へは届かない @test(sake-linux-core userns::tests::tracing_reaches_only_downwards)
    #[must_use]
    pub fn reach(&self, tracer: Asker, target: u32) -> Reach {
        let place = self.place(target);
        let peer = self.place(tracer.process) == place && (self.capable(tracer.process) || !self.capable(target));
        Reach { peer, capable: self.capable_in(tracer, place) }
    }

    /// プロセス `process` の居る名前空間。
    #[must_use]
    pub fn place(&self, process: u32) -> Place {
        Place(self.space_of(process))
    }

    /// `asker` が、名前空間 `place` の権限を持つか (Linux の `ns_capable`)。
    ///
    /// # 契約
    /// - 後: 始めの利用者 0 はどこでも持ち、他は自分の名前空間かその中のものだけ @test(sake-linux-core userns::tests::capability_reaches_only_downwards)
    #[must_use]
    pub fn capable_in(&self, asker: Asker, place: Place) -> bool {
        self.has_capability(asker.process, asker.user, place.0)
    }

    /// `place` が、`outer` かその中の名前空間か。
    ///
    /// # 契約
    /// - 後: 親をたどって `outer` に着くなら `true` @test(sake-linux-core userns::tests::capability_reaches_only_downwards)
    #[must_use]
    pub fn within(&self, place: Place, outer: Place) -> bool {
        let mut at = place.0;
        loop {
            if at == outer.0 {
                return true;
            }
            let Some(space) = self.space(at) else { return false };
            at = space.parent;
        }
    }

    /// 親の名前空間。始めのものは `None`。
    #[must_use]
    pub fn parent(&self, place: Place) -> Option<Place> {
        self.space(place.0).map(|space| Place(space.parent))
    }

    /// 作った利用者。始めのものは利用者 0。
    #[must_use]
    pub fn owner_of(&self, place: Place) -> Global {
        match self.space(place.0) {
            Some(space) => space.owner,
            None => Global::new(0),
        }
    }

    /// 作った名前空間の nsfs の inode の番号。始めのものは `None`。
    #[must_use]
    pub fn number_of(&self, place: Place) -> Option<u32> {
        self.space(place.0).map(|space| space.number)
    }

    /// nsfs の inode の番号が `number` の、作った名前空間。
    #[must_use]
    pub fn numbered(&self, number: u32) -> Option<Place> {
        self.spaces.iter().position(|space| space.number == number).map(|at| Place(Some(at)))
    }

    /// `process` が新しい名前空間を作れるか。
    ///
    /// # 契約
    /// - 拒む: 今の利用者かグループに対応が無ければ EPERM、深さの上限を超えれば ENOSPC
    /// - 後: 変えない @test(sake-linux-core userns::tests::a_new_space_is_empty_and_capable)
    pub fn may_create(&self, process: u32, own: Credentials) -> Result<(), Errno> {
        if self.ids(process, Side::User).inside(own.user).is_none() || self.ids(process, Side::Group).inside(own.group).is_none() {
            return Err(Errno::NotPermitted);
        }
        if self.level(self.space_of(process)) > DEEPEST {
            return Err(Errno::NoSpace);
        }
        Ok(())
    }
}
