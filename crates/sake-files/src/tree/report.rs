//! 状態の答えと照合。

use sake_num::{Absent, len64, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::{Answer, DirectoryLinks, Failure, Mounted, Rules};
use crate::shown::Stat;

use super::{count, LINK_PAGE, NodeId, PROCESS_LINKS, THREAD_LINKS, Tree};
use super::node::{Body, Origin};

impl Tree {
    /// `stat` の示すもの。`content` は、ファイルならその内容の長さ、`held` はそれを置いている所の大きさ。
    pub(crate) fn stat(&self, rules: &Rules, id: NodeId, content: u64, held: u64) -> Answer<Stat> {
        let node = self.node(id)?;
        let mounted = Mounted::holding(node);
        let shows_processes = matches!(mounted, Mounted::Processes | Mounted::System);
        let (mut held, kind) = (held, self.kind(id)?);
        let (links, size) = match &node.body {
            Body::File | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => (node.names, content),
            // (nsfs の節は名前を持たないが、リンク数は 1 で、番号は名前空間の番号)
            Body::Namespace(namespace) => {
                return Ok(Stat { number: u64::from(namespace.number), kind, mode: node.mode, links: 1, owner: node.owner, size: 0, held: 0, times: node.times, mounted });
            }
            Body::Link(to) => {
                if to.len() > rules.link_inline {
                    held = LINK_PAGE;
                }
                (node.names, len64(to.len()))
            }
            Body::Directory(directory) => {
                let entries = len64(directory.len());
                // (`/proc` の下のディレクトリは大きさを持たず、プロセスのディレクトリのリンク数は中身に依らない)
                if shows_processes {
                    let links = match node.origin {
                        Origin::Settings => 1,
                        // (並ばないスレッドのディレクトリは数えない)
                        Origin::Processes if directory.parent == id => directory.directories.saturating_add(2).saturating_sub(self.thread_count()),
                        Origin::Descriptors(_) | Origin::Details(_) | Origin::NamespaceLinks => 2,
                        Origin::Threads | Origin::System => self.directory(id)?.directories.saturating_add(2),
                        Origin::Thread => THREAD_LINKS,
                        Origin::User | Origin::Shared | Origin::Devices | Origin::Processes | Origin::Namespaces | Origin::Temporary(_) => PROCESS_LINKS,
                    };
                    return Ok(Stat { number: id.0, kind, mode: node.mode, links, owner: node.owner, size: 0, held: 0, times: node.times, mounted });
                }
                let links = match rules.directory_links {
                    DirectoryLinks::Entries => entries.saturating_add(2),
                    // (消されたディレクトリは、`.` の数も失う)
                    DirectoryLinks::Directories if node.names == 0 => 0,
                    DirectoryLinks::Directories => directory.directories.saturating_add(2),
                };
                (links, rules.directory_size.each.saturating_mul(entries).saturating_add(rules.directory_size.empty))
            }
        };
        Ok(Stat { number: id.0, kind, mode: node.mode, links, owner: node.owner, size, held, times: node.times, mounted })
    }

    /// 木が、名前・使っているもの・`..` について合っているかを確かめる。`users` は木の外で使っているものの全て。
    pub(crate) fn audit(&self, users: &[NodeId]) -> Answer<()> {
        let mut names = BTreeMap::from([(Tree::ROOT, 1_u64)]);
        // (繋いだ所の根は、繋ぎの表が持つ)
        for root in self.mounted_roots() {
            names.insert(root, 1);
        }
        let mut holds: BTreeMap<NodeId, u64> = BTreeMap::new();
        for id in users {
            count(&mut holds, *id);
        }
        for attached in self.mounts.all() {
            if let Some(point) = attached.point.on() {
                count(&mut holds, point.node);
            }
        }
        for root in self.mounts.roots() {
            count(&mut holds, root);
        }
        for (at, node) in &self.nodes {
            let Body::Directory(directory) = &node.body else { continue };
            let mut inner = 0_u64;
            for id in directory.nodes() {
                count(&mut names, id);
                inner = inner.saturating_add(u64::from(self.is_directory(id)?));
                if self.is_directory(id)? && self.directory(id)?.parent != *at {
                    return Err(Failure::Broken("ディレクトリの親が、名前を持つ所と違う"));
                }
            }
            if inner != directory.directories {
                return Err(Failure::Broken("中のディレクトリの数"));
            }
            if *at != Tree::ROOT && !self.is_new_root(*at) {
                count(&mut holds, directory.parent);
            }
            if node.names == 0 && !directory.is_empty() {
                return Err(Failure::Broken("消されたディレクトリに名前がある"));
            }
            if node.names != 0 && !self.hangs(*at)? {
                return Err(Failure::Broken("ディレクトリが根の下に無い"));
            }
        }
        for (id, node) in &self.nodes {
            if names.get(id).copied().absent(Absent::NotFound, 0) != node.names {
                return Err(Failure::Broken("名前の数が合わない"));
            }
            if holds.get(id).copied().absent(Absent::NotFound, 0) != node.holds {
                return Err(Failure::Broken("使っている数が合わない"));
            }
            if node.names == 0 && node.holds == 0 {
                return Err(Failure::Broken("使われないものが残っている"));
            }
        }
        if names.keys().chain(holds.keys()).all(|id| self.nodes.contains_key(id)) { Ok(()) } else { Err(Failure::Broken("無いものを指している")) }
    }
}
