//! `mount` と `umount`、名前空間ごとの繋ぎの写しと片付け。

use sake_num::{Absent, OrAbsent as _};

use crate::namespace::Space;
use crate::store::Store;
use crate::tree::mounts::{Locking, MountId, Spot};
use crate::Kind;
use crate::processes::Process;
use crate::{Refusal, Answer, Failure, Files, Identity, Links, MountFlags, Mounted, Path, Recursion, Temporary};

/// 使う者の居る所を外すか (`MNT_DETACH`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detaching {
    /// 使う者が居れば断る。
    Idle,
    /// 名前からすぐに外し、使う者が居なくなったら片付ける。
    Lazy,
}

/// `mountinfo` の一行になる、後から繋いだ所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    /// 繋ぎの番号。
    pub id: u32,
    /// 繋いだ先のある繋ぎの番号。名前空間の根の繋ぎには無い。
    pub under: Option<u32>,
    /// 繋いだ先の、プロセスの根からの名前。
    pub point: Vec<u8>,
    /// 繋いだもの。
    pub volume: AttachedVolume,
    /// 繋いだ所の根の、置き場所の中の名前。
    pub root: Vec<u8>,
    /// 繋ぎの設定。
    pub flags: MountFlags,
}

/// 繋いだもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttachedVolume {
    /// `mount` で作った tmpfs。
    Temporary {
        /// tmpfs の番号 ([`Mounted::Temporary`])。
        instance: u32,
        /// `mount` の呼び出しが渡した、繋いだものの名前。
        source: Vec<u8>,
        /// 根の権限。
        mode: u16,
        /// 根の持ち主。
        owner: Identity,
    },
    /// 起動のときからある所の一部。
    Built(BuiltPart),
}

/// 起動のときからある所のうち、別の所に繋げるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltPart {
    /// 根の木。
    Root,
    /// `/sys`。
    System,
    /// `/proc`。
    Processes,
    /// `/dev`。
    Devices,
    /// `/dev/shm`。
    Shared,
}

/// 繋いだ所の根が、起動のときからある所のどれにあるか。名前の無いものの所は、繋げない。
const fn built_part(mounted: Mounted) -> Answer<BuiltPart> {
    match mounted {
        Mounted::Root => Ok(BuiltPart::Root),
        Mounted::System => Ok(BuiltPart::System),
        Mounted::Processes => Ok(BuiltPart::Processes),
        Mounted::Devices => Ok(BuiltPart::Devices),
        Mounted::Shared => Ok(BuiltPart::Shared),
        Mounted::Pipes | Mounted::Sockets | Mounted::Anonymous | Mounted::Namespaces | Mounted::Temporary(_) => Err(Failure::Broken("繋げない所を繋いでいる")),
    }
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

    /// `source` の指すものを、`target` にも繋ぐ (`MS_BIND`)。呼ぶ側が権限を確かめる。
    ///
    /// # 契約
    /// - 拒む: どちらかが無ければ `Refusal::NoEntry`、片方だけがディレクトリなら `Refusal::NotDirectory`、他の名前空間のものか、外せない繋ぎを外した形になれば `Refusal::Invalid`
    /// - 後: `target` は `source` と同じものを指し、その中の変更はどちらからも見える @test(namespaces_look_like_linux) @test(sake-files::mounting a_bound_directory_shows_the_same_files)
    pub fn bind_mount(&mut self, source: Path<'_>, target: Path<'_>, recursion: Recursion) -> Answer<()> {
        let point = self.existing(target, Links::Follow)?;
        let from = self.existing(source, Links::Follow)?;
        self.tree.bind(from, point, recursion)
    }

    /// 名前の指すものが、今のプロセスから見て繋いだ所の根か。
    ///
    /// # 契約
    /// - 拒む: 無ければ `Refusal::NoEntry`
    /// - 後: 木の根、起動のときからある所の根、後から繋いだ所の根 @test(namespaces_look_like_linux)
    pub fn is_mount_root(&mut self, path: Path<'_>) -> Answer<bool> {
        let found = self.existing(path, Links::Follow)?;
        Ok(self.tree.is_mount_root(found))
    }

    /// 名前の指す繋いだ所を外す (`umount2`)。呼ぶ側が権限を確かめる。
    ///
    /// # 契約
    /// - 拒む: 繋いだ所の根でないか、外せない繋ぎなら `Refusal::Invalid`、使う者が居れば `Refusal::Busy`
    /// - 後: 名前は隠していたディレクトリを指し、使う者の居なくなった所は中身ごと消える @test(namespaces_look_like_linux) @test(sake-files::mounting mounting_hides_and_unmounting_shows_again)
    pub fn unmount(&mut self, path: Path<'_>, links: Links, detaching: Detaching) -> Answer<()> {
        let root = self.existing(path, links)?;
        let space = self.tree.mounts.space_of(self.tree.process());
        // (`.` と `/` は繋ぎを渡らずに引くので、上に重ねた繋ぎをここで渡る。Linux の `LOOKUP_MOUNTPOINT`)
        let root = self.tree.mounts.cross(space, root);
        self.tree.detachable(root, detaching == Detaching::Lazy)?;
        self.tree.unmount(space, root.mount)?;
        self.sweep()
    }

    /// 名前の指す繋ぎの旗を `flags` にする (`MS_REMOUNT|MS_BIND`)。
    ///
    /// # 契約
    /// - 拒む: 今の名前空間の繋ぎの根でなければ EINVAL、写したときに付いていた旗を外すなら EPERM、
    ///   書く向きに開いた者が居るのに読み取り専用にするなら EBUSY
    /// - 後: その繋ぎを通る操作は `flags` に従う @test(namespaces_look_like_linux) @test(sake-files::mounting a_read_only_mount_refuses_changes)
    pub fn remount(&mut self, path: Path<'_>, flags: MountFlags) -> Answer<()> {
        let found = self.existing(path, Links::Follow)?;
        let space = self.tree.mounts.space_of(self.tree.process());
        let spot = self.tree.mounts.cross(space, found);
        let attached = self.tree.mounts.table(space).iter().find(|attached| attached.id == spot.mount && attached.root == spot.node);
        let (before, pinned) = attached.map(|attached| (attached.flags, attached.pinned)).ok_or(Failure::Refused(Refusal::Invalid))?;
        if !flags.keeps(pinned) {
            return Err(Refusal::NotPermitted.into());
        }
        if flags.read_only && !before.read_only && self.open_for_writing(spot.mount)? {
            return Err(Refusal::Busy.into());
        }
        self.tree.mounts.reflag(space, spot.mount, flags);
        Ok(())
    }

    /// 繋ぎ `mount` を通って、書く向きに開いたファイルがあるか。
    fn open_for_writing(&self, mount: MountId) -> Answer<bool> {
        for (description, node) in self.table.written() {
            if self.tree.mounts.opened_at(description, node).mount == mount && self.tree.kind(node)? == Kind::File {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `new` を名前空間の根にして、今までの根を `old` に移す (`pivot_root`)。
    ///
    /// # 契約
    /// - 拒む: ディレクトリでなければ ENOTDIR、消されていれば ENOENT、どちらかが今の根の繋ぎなら EBUSY、
    ///   繋いだ所の根でないか、`old` が `new` の下に無いか、`new` が今の根の下に無ければ EINVAL
    /// - 後: 同じ根と居る所のプロセスは新しい根に移る @test(namespaces_look_like_linux)
    pub fn pivot_root(&mut self, new: Path<'_>, old: Path<'_>) -> Answer<()> {
        let new = self.directory_at(new)?;
        let old = self.directory_at(old)?;
        for freed in self.tree.pivot(new, old)? {
            self.discard(Some(freed))?;
        }
        self.sweep()
    }

    /// 名前の指すディレクトリ。
    fn directory_at(&mut self, path: Path<'_>) -> Answer<Spot> {
        let spot = self.existing(path, Links::Follow)?;
        if !self.tree.is_directory(spot.node)? {
            return Err(Refusal::NotDirectory.into());
        }
        Ok(spot)
    }

    /// プロセス `process` を、その繋ぎの写しの名前空間 `to` に入れる (`CLONE_NEWNS`)。
    ///
    /// # 契約
    /// - 後: この後の繋ぎと外しは、写した方だけを変える @test(namespaces_look_like_linux) @test(sake-files::mounting a_copied_space_changes_alone)
    pub fn unshare_mounts(&mut self, process: Process, to: u32, locking: Locking) -> Answer<()> {
        let from = self.tree.mounts.space_of(process);
        let renamed = self.tree.mounts.copy((from, to), locking);
        self.tree.follow_copy(process, &renamed);
        let used: Vec<_> = self.tree.mounts.table(to).iter().flat_map(|attached| attached.point.on().map(|point| point.node).into_iter().chain([attached.root])).collect();
        for node in used {
            self.tree.hold(node);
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
        let freed = self.tree.stand(process, Some(self.tree.mounts.top(space)))?;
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
            // (根の繋ぎは、その根の名前で並ぶ)
            let at = attached.point.on().absent(Absent::Unset, Spot { mount: attached.id, node: attached.root });
            let way = self.tree.way_in(root, at, false)?;
            if !way.inside {
                continue;
            }
            let volume = match self.tree.instance(attached.root)? {
                Some(instance) => {
                    let node = self.tree.temporary_root(instance)?;
                    AttachedVolume::Temporary { instance, source: attached.source.to_vec(), mode: node.mode, owner: node.owner }
                }
                None => AttachedVolume::Built(built_part(Mounted::holding(self.tree.node(attached.root)?))?),
            };
            listed.push(Attachment { id: attached.id.number(), under: attached.point.on().map(|point| point.mount.number()), point: way.path, volume, root: self.tree.path_in_volume(attached.root)?, flags: attached.flags });
        }
        Ok(listed)
    }

    /// 繋ぎが無く、使う者も居なくなった所を片付ける。
    pub(crate) fn sweep(&mut self) -> Answer<()> {
        if self.tree.mounts.doomed().is_empty() {
            return Ok(());
        }
        let users = self.users()?;
        for freed in self.tree.clear_detached(&users)? {
            self.discard(Some(freed))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
