//! 持ち主とグループを変える (`chown`)。

use crate::Links;
use sake_num::{Absent, OrAbsent as _};
use crate::store::Store;
use crate::table::Target;
use crate::tree::{Body, Reached};
use crate::{Answer, Case, Failure, Files, Identity, Manner, Path, Refusal};

/// set-user-ID の印。
const SET_USER: u16 = 0o4000;
/// set-group-ID の印。
const SET_GROUP: u16 = 0o2000;
/// グループの実行の許可。
const GROUP_RUNS: u16 = 0o010;

/// 持ち主とグループへの頼み。`None` は変えない (`-1`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ownership {
    /// 持ち主。
    pub user: Option<u32>,
    /// グループ。
    pub group: Option<u32>,
}

impl Ownership {
    /// 呼んだプロセスの利用者の名前空間に対応の無い番号を頼んだ欄の値。-1 は「変えない」なので、頼みには他に現れない。
    pub const UNMAPPED: u32 = u32::MAX;
}

/// 特権の無い利用者 `caller` が、持ち主 `owner`・権限 `mode` のものへ `wanted` を頼んだ結果の、持ち主と権限。`directory` はディレクトリか。
///
/// # 契約
/// - 拒む: 対応の無い番号は `Refusal::Invalid`。持ち主を頼めば、持ち主が自分のものに今の持ち主を頼む他は `Refusal::NotPermitted`。グループを頼めば、持ち主が自分のグループか今のグループを頼む他も同じ
/// - 後: ディレクトリでなければ set-user-ID の印と、グループが実行できる set-group-ID の印 (持ち主のグループに属さなければ set-group-ID の印) を外す @test(sake-files owner::tests::only_the_owner_changes_ownership) @test(sake-linux processes_behave_like_linux)
///
/// # Errors
///
/// 許されなければ [`Refusal::NotPermitted`]。
pub fn owned(owner: Identity, caller: Identity, mode: u16, directory: bool, wanted: Ownership) -> Result<(Identity, u16), Refusal> {
    if wanted.user == Some(Ownership::UNMAPPED) || wanted.group == Some(Ownership::UNMAPPED) {
        return Err(Refusal::Invalid);
    }
    let own = owner.user == caller.user;
    if let Some(user) = wanted.user
        && !(own && user == owner.user)
    {
        return Err(Refusal::NotPermitted);
    }
    if let Some(group) = wanted.group
        && !(own && (group == caller.group || group == owner.group))
    {
        return Err(Refusal::NotPermitted);
    }
    let after = Identity { user: wanted.user.absent(Absent::Omitted, owner.user), group: wanted.group.absent(Absent::Omitted, owner.group) };
    let mut kept = mode;
    if !directory {
        kept &= !SET_USER;
        if mode & GROUP_RUNS != 0 || owner.group != caller.group {
            kept &= !SET_GROUP;
        }
    }
    Ok((after, kept))
}

impl<S: Store> Files<S> {
    /// 名前のものの持ち主とグループを変える。`follow` は最後のリンクの扱い。
    ///
    /// # 契約
    /// - 拒む: 無いか、[`owned`] が断れば `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: 持ち主とグループと権限は [`owned`] の通りで、状態を変えた時刻が新しい @test(sake-linux processes_behave_like_linux)
    /// - 失敗: 変えうる self.tree — たどったリンクの読んだ時刻だけ
    pub fn set_owner(&mut self, path: Path<'_>, follow: Links, wanted: Ownership) -> Answer<()> {
        let reached = self.reach(path, follow)?;
        self.change_owner(&reached, wanted)
    }

    /// 開いたものの持ち主とグループを変える。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前のものと同じ理由なら `Refusal`、外の口なら `Failure::Unmeasured`
    /// - 後: [`Files::set_owner`] と同じ。パイプは自分の持ち主とグループのままなので、許される頼みは何も変えない @test(sake-linux processes_behave_like_linux)
    pub fn set_owner_open(&mut self, fd: i32, wanted: Ownership) -> Answer<()> {
        self.opened(fd)?;
        self.set_owner_named(fd, wanted)
    }

    /// 記述子の指すものの持ち主とグループを変える。名前の指す所だけを開いた記述子でもよい (空の名前の `fchownat`)。
    ///
    /// # 契約
    /// - 拒む: [`Files::set_owner_open`] と同じ。ただし名前の指す所だけを開いた記述子は断らない
    /// - 後: 持ち主とグループが変わる @test(processes_behave_like_linux)
    pub fn set_owner_named(&mut self, fd: i32, wanted: Ownership) -> Answer<()> {
        match self.table.located(fd)?.target {
            Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. } => {
                let reached = self.reach_open(fd, id)?;
                self.change_owner(&reached, wanted)
            }
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) => {
                let own = self.own.identity;
                Ok(owned(own, own, 0, false, wanted).map(|_| ())?)
            }
            // (anon_inode の節は、持ち主も権限も変えられない)
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) => Err(Refusal::NotSupported.into()),
            // (輪の節は作った利用者のもので、変えた結果は確かめていない)
            Target::Ring(_) | Target::Outside(_) => Err(Failure::Unmeasured(Case::Outside)),
        }
    }

    fn change_owner(&mut self, reached: &Reached, wanted: Ownership) -> Answer<()> {
        let id = reached.node;
        self.tree.writable(reached.mount)?;
        // (名前空間の持ち主は変えられない。何も変えない頼みは成功する)
        if self.immutable(id)? {
            return if wanted == (Ownership { user: None, group: None }) { Ok(()) } else { Err(Refusal::NotPermitted.into()) };
        }
        self.tree.plain(id)?;
        if self.own.identity.user == 0 || self.rules.manner == Manner::Xnu {
            return Err(Failure::Unmeasured(Case::Superuser));
        }
        let node = self.tree.node(id)?;
        let directory = matches!(node.body, Body::Directory(_));
        let (owner, mode) = owned(node.owner, self.own.identity, node.mode, directory, wanted)?;
        self.tree.set_owner(reached, owner, mode)
    }
}

#[cfg(test)]
mod tests;
