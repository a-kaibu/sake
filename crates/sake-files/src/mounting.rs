//! `mount` と `umount`、名前空間ごとの繋ぎの写しと片付け。

use sake_num::{Absent, OrAbsent as _};

use crate::namespace::Space;
use crate::store::Store;
use crate::tree::mounts::{Locking, Spot};
use crate::processes::Process;
use crate::{Answer, Files, Identity, Links, MountFlags, Mounted, Path, Temporary};

/// 使う者の居る所を外すか (`MNT_DETACH`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detaching {
    /// 使う者が居れば断る。
    Idle,
    /// 名前からすぐに外し、使う者が居なくなったら片付ける。
    Lazy,
}

/// `mountinfo` の一行になる、繋いだ tmpfs。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    /// 繋いだ先のある所。
    pub under: MountedUnder,
    /// 繋いだ先の、プロセスの根からの名前。
    pub point: Vec<u8>,
    /// tmpfs の番号 ([`Mounted::Temporary`])。
    pub instance: u32,
    /// `mount` の呼び出しが渡した、繋いだものの名前。
    pub source: Vec<u8>,
    /// 繋ぎの設定。
    pub flags: MountFlags,
    /// 根の権限。
    pub mode: u16,
    /// 根の持ち主。
    pub owner: Identity,
}

/// 繋いだ先のある所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountedUnder {
    /// 後から繋いだ所と、その tmpfs の番号。
    Attached(u32),
    /// 起動のときからある所。
    Built(Mounted),
}

impl<S: Store> Files<S> {
    /// 名前の指すディレクトリに、空の tmpfs を繋ぐ。呼ぶ側が権限を確かめる。
    ///
    /// # 契約
    /// - 拒む: 無ければ `Refusal::NoEntry`、ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: 名前は空のディレクトリを指し、元の中身は隠れる @test(namespaces_look_like_linux) @test(sake-files::mounting mounting_hides_and_unmounting_shows_again)
    pub fn mount_temporary(&mut self, path: Path<'_>, source: &[u8], temporary: Temporary) -> Answer<()> {
        let point = self.existing(path, Links::Follow)?;
        self.tree.mount_temporary(point, source, temporary)
    }

    /// 名前の指すものが、今のプロセスから見て繋いだ所の根か。
    ///
    /// # 契約
    /// - 拒む: 無ければ `Refusal::NoEntry`
    /// - 後: 木の根、起動のときからある所の根、後から繋いだ所の根 @test(namespaces_look_like_linux)
    pub fn is_mount_root(&mut self, path: Path<'_>) -> Answer<bool> {
        let found = self.existing(path, Links::Follow)?;
        self.tree.is_mount_root(found)
    }

    /// 名前の指す繋いだ所を外す (`umount2`)。呼ぶ側が権限を確かめる。
    ///
    /// # 契約
    /// - 拒む: 繋いだ所の根でないか、外せない繋ぎなら `Refusal::Invalid`、使う者が居れば `Refusal::Busy`
    /// - 後: 名前は隠していたディレクトリを指し、使う者の居なくなった所は中身ごと消える @test(namespaces_look_like_linux) @test(sake-files::mounting mounting_hides_and_unmounting_shows_again)
    pub fn unmount(&mut self, path: Path<'_>, links: Links, detaching: Detaching) -> Answer<()> {
        let root = self.existing(path, links)?;
        self.tree.detachable(root, detaching == Detaching::Lazy)?;
        let space = self.tree.mounts.space_of(self.tree.process());
        self.tree.unmount(space, root.mount)?;
        self.sweep()
    }

    /// プロセス `process` を、その繋ぎの写しの名前空間 `to` に入れる (`CLONE_NEWNS`)。
    ///
    /// # 契約
    /// - 後: この後の繋ぎと外しは、写した方だけを変える @test(namespaces_look_like_linux) @test(sake-files::mounting a_copied_space_changes_alone)
    pub fn unshare_mounts(&mut self, process: Process, to: u32, locking: Locking) -> Answer<()> {
        let from = self.tree.mounts.space_of(process);
        let renamed = self.tree.mounts.copy((from, to), locking);
        self.tree.follow_copy(process, &renamed);
        let points: Vec<_> = self.tree.mounts.table(to).iter().map(|attached| attached.point.node).collect();
        for point in points {
            self.tree.hold(point);
        }
        self.tree.mounts.enter(process, to);
        self.settle_mounts()
    }

    /// プロセス `process` を、在る名前空間 `space` (`None` は始めのもの) に入れる (`setns`)。根と居る所は、名前空間の根になる。
    ///
    /// # 契約
    /// - 後: 名前は `space` の繋ぎを渡って引く @test(sake-files::mounting a_copied_space_changes_alone)
    pub fn join_mounts(&mut self, process: Process, space: Option<u32>) -> Answer<()> {
        let space = space.absent(Absent::Omitted, crate::tree::mounts::first());
        self.tree.mounts.enter(process, space);
        let freed = self.tree.root_at(process, None)?;
        self.discard(freed)?;
        let freed = self.tree.stand(process, Some(Spot::ROOT))?;
        self.discard(freed)?;
        self.settle_mounts()
    }

    /// プロセスも開いた記述子も無くなった名前空間の繋ぎを外し、使う者の無い所を片付ける。
    pub(crate) fn settle_mounts(&mut self) -> Answer<()> {
        let opened = self.tree.opened_namespaces(Space::Mount);
        for space in self.tree.mounts.empty() {
            if !opened.contains(&space) {
                let removed = self.tree.mounts.dissolve(space);
                self.tree.forsake(removed)?;
            }
        }
        self.sweep()
    }

    /// プロセス `process` の見る、後から繋いだ所の全て。繋いだ順で、根の外のものは並ばない。
    ///
    /// # 契約
    /// - 後: 外した所と、他の名前空間で繋いだ所は並ばない @test(namespaces_look_like_linux) @test(sake-files::mounting a_copied_space_changes_alone)
    pub fn attachments(&self, process: Process) -> Answer<Vec<Attachment>> {
        let (space, root) = (self.tree.mounts.space_of(process), self.tree.root_of(process));
        let table = self.tree.mounts.table(space);
        let mut listed = Vec::new();
        for attached in table {
            let way = self.tree.way_in(root, attached.point, false)?;
            let Some(instance) = self.tree.instance(attached.root)? else { continue };
            if !way.inside {
                continue;
            }
            let mut outer = None;
            for other in table {
                if other.id == attached.point.mount {
                    outer = self.tree.instance(other.root)?.map(MountedUnder::Attached);
                }
            }
            let under = match outer {
                Some(under) => under,
                None => MountedUnder::Built(Mounted::holding(self.tree.node(attached.point.node)?)),
            };
            let node = self.tree.node(attached.root)?;
            listed.push(Attachment { under, point: way.path, instance, source: attached.source.to_vec(), flags: attached.flags, mode: node.mode, owner: node.owner });
        }
        Ok(listed)
    }

    /// 繋ぎが無く、使う者も居なくなった所を片付ける。
    pub(crate) fn sweep(&mut self) -> Answer<()> {
        if self.tree.mounts.doomed().is_empty() {
            return Ok(());
        }
        let users = self.users()?;
        for root in self.tree.abandoned(&users)? {
            for freed in self.tree.raze(root)? {
                self.discard(Some(freed))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
