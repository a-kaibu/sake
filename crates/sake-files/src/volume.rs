//! 繋がっている所ごとの大きさ (`statfs`)。

use crate::MountFlags;
use crate::Links;
use crate::Case;
use crate::store::{PAGE, Store};
use crate::table::Target;
use crate::tree::{Body, Node, NodeId, Origin};
use crate::{Answer, Failure, Files, Path};

/// ものの置かれている所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mounted {
    /// 根の木。
    Root,
    /// `/proc`。
    Processes,
    /// `/dev`。
    Devices,
    /// パイプ。
    Pipes,
    /// `/dev/shm`。
    Shared,
    /// ソケット。
    Sockets,
    /// 名前の無い節 (anon_inode)。
    Anonymous,
    /// 名前空間の節 (nsfs)。
    Namespaces,
    /// `/sys` (sysfs)。
    System,
    /// `mount` で繋いだ tmpfs と、その番号。
    Temporary(u32),
}

/// 一つの所の大きさ。塊は 4096 バイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    /// 所。
    pub mounted: Mounted,
    /// 通った繋ぎの旗。
    pub flags: MountFlags,
    /// 全ての塊の数。
    pub blocks: u64,
    /// 空いた塊の数。
    pub free: u64,
    /// 持てるものの数。
    pub files: u64,
    /// 後いくつ持てるか。
    pub free_files: u64,
}

impl Mounted {
    /// 木の中の `node` の置かれている所。
    pub(crate) const fn holding(node: &Node) -> Mounted {
        match node.origin {
            // (装置は `/dev` にしか置けない)
            Origin::User if matches!(node.body, Body::Device(_)) => Mounted::Devices,
            Origin::User => Mounted::Root,
            Origin::Shared => Mounted::Shared,
            Origin::Devices => Mounted::Devices,
            Origin::Processes | Origin::Settings | Origin::Descriptors(_) | Origin::Details(_) | Origin::NamespaceLinks | Origin::Threads | Origin::Thread => Mounted::Processes,
            Origin::Namespaces => Mounted::Namespaces,
            Origin::System => Mounted::System,
            Origin::Temporary(number) => Mounted::Temporary(number),
        }
    }
}

impl<S: Store> Files<S> {
    /// 名前のものの置かれている所の大きさ。最後のシンボリックリンクはたどる。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければその理由
    /// - 後: `/proc` は全て 0、他は置き場所の大きさと残り @test(files_match_linux)
    /// - 失敗: 変えうる self.tree — たどったリンクの読んだ時刻だけ
    pub fn volume(&mut self, path: Path<'_>) -> Answer<Counts> {
        let spot = self.existing(path, Links::Follow)?;
        Ok(Counts { flags: self.tree.mounts.flags(spot.mount), ..self.counted(spot.node)? })
    }

    /// 記述子の指すものの置かれている所の大きさ。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、外の口なら `Failure::Unmeasured`
    /// - 後: [`Files::volume`] と同じで、パイプは全て 0 @test(files_match_linux)
    pub fn volume_open(&self, fd: i32) -> Answer<Counts> {
        let target = self.table.located(fd)?.target;
        if let Target::Outside(_) = target {
            return Err(Failure::Unmeasured(Case::Outside));
        }
        let counts = self.volume_of(target)?;
        Ok(match target {
            Target::Node(node) | Target::Fifo { node, .. } | Target::Terminal { node, .. } => Counts { flags: self.tree.mounts.flags(self.tree.mounts.opened_at(self.table.description_id(fd)?, node).mount), ..counts },
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) => counts,
        })
    }

    /// 開いたものの指す先 `target` のある所の大きさ。外の口はパイプの所。
    pub(crate) fn volume_of(&self, target: Target) -> Answer<Counts> {
        match target {
            Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. } => self.counted(id),
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Outside(_) => Ok(Counts { mounted: Mounted::Pipes, blocks: 0, free: 0, files: 0, free_files: 0, flags: MountFlags::default() }),
            Target::Socket(_) | Target::Inet(_) | Target::Route(_) => Ok(Counts { mounted: Mounted::Sockets, blocks: 0, free: 0, files: 0, free_files: 0, flags: MountFlags::default() }),
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) => Ok(Counts { mounted: Mounted::Anonymous, blocks: 0, free: 0, files: 0, free_files: 0, flags: MountFlags::default() }),
        }
    }

    /// 記述子の指すものが、書き残す先を持つか (`fsync` が成り立つ)。普通のファイルと、`/proc` の外のディレクトリが持つ。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: パイプ・装置・外の口・`/proc` の下は持たない @test(processes_behave_like_linux)
    pub fn flushes(&self, fd: i32) -> Answer<bool> {
        let Target::Node(id) = self.table.description(fd)?.target else { return Ok(false) };
        let node = self.tree.node(id)?;
        Ok(match node.body {
            Body::File | Body::Directory(_) => !matches!(node.origin, Origin::Processes | Origin::Settings | Origin::Descriptors(_) | Origin::Details(_) | Origin::NamespaceLinks | Origin::Threads | Origin::Thread | Origin::System),
            Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(_) | Body::Namespace(_) => false,
        })
    }

    fn counted(&self, id: NodeId) -> Answer<Counts> {
        let node = self.tree.node(id)?;
        let mounted = Mounted::holding(node);
        let (blocks, free) = match mounted {
            Mounted::Processes | Mounted::Pipes | Mounted::Sockets | Mounted::Anonymous | Mounted::Namespaces | Mounted::System => (0, 0),
            Mounted::Root | Mounted::Devices | Mounted::Shared | Mounted::Temporary(_) => {
                let space = self.store.space();
                (space.total / PAGE, space.free / PAGE)
            }
        };
        // (tmpfs の既定と同じく、持てるものの数は塊の数)
        let used = match mounted {
            Mounted::Processes | Mounted::Pipes | Mounted::Sockets | Mounted::Anonymous | Mounted::Namespaces | Mounted::System => 0,
            Mounted::Root | Mounted::Devices | Mounted::Shared | Mounted::Temporary(_) => self.tree.count(),
        };
        Ok(Counts { mounted, blocks, free, files: blocks, free_files: blocks.saturating_sub(used), flags: MountFlags::default() })
    }
}
