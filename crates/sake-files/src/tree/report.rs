//! 状態の答えと照合。

use sake_num::{Absent, len64, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::{Answer, Case, DirectoryLinks, Failure, Rules};
use crate::shown::Stat;

use super::{count, LINK_PAGE, NodeId, PROCESS_LINKS, Tree};
use super::node::{Body, Origin};

impl Tree {
    /// `stat` の示すもの。`content` は、ファイルならその内容の長さ、`held` はそれを置いている所の大きさ。
    pub(crate) fn stat(&self, rules: &Rules, id: NodeId, content: u64, held: u64) -> Answer<Stat> {
        let node = self.node(id)?;
        let shows_processes = match node.origin {
            Origin::User => false,
            Origin::Processes | Origin::Settings | Origin::Descriptors(_) => true,
            // (`/dev` のリンクは、指す名前だけを持つ。装置とディレクトリは、実機の番号や大きさに依る)
            Origin::Devices => match &node.body {
                Body::Link(to) => return Ok(Stat { number: id.0, kind: self.kind(id)?, mode: node.mode, links: node.names, owner: node.owner, size: len64(to.len()), held: 0, times: node.times, kernel: false }),
                Body::File | Body::Directory(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => return Err(Failure::Unmeasured(Case::Processes)),
            },
        };
        let (mut held, kind) = (held, self.kind(id)?);
        let (links, size) = match &node.body {
            Body::File | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => (node.names, content),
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
                        Origin::Processes if directory.parent == Tree::ROOT => directory.directories.saturating_add(2),
                        Origin::Descriptors(_) => 2,
                        Origin::User | Origin::Devices | Origin::Processes => PROCESS_LINKS,
                    };
                    return Ok(Stat { number: id.0, kind, mode: node.mode, links, owner: node.owner, size: 0, held: 0, times: node.times, kernel: true });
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
        Ok(Stat { number: id.0, kind, mode: node.mode, links, owner: node.owner, size, held, times: node.times, kernel: shows_processes })
    }

    /// 木が、名前・使っているもの・`..` について合っているかを確かめる。`users` は木の外で使っているものの全て。
    pub(crate) fn audit(&self, users: &[NodeId]) -> Answer<()> {
        let mut names = BTreeMap::from([(Tree::ROOT, 1_u64)]);
        let mut holds: BTreeMap<NodeId, u64> = BTreeMap::new();
        for id in users {
            count(&mut holds, *id);
        }
        for (at, node) in &self.nodes {
            let Body::Directory(directory) = &node.body else { continue };
            let mut inner = 0_u64;
            for id in directory.nodes() {
                count(&mut names, id);
                inner = inner.saturating_add(u64::from(self.is_directory(id)?));
                if self.is_directory(id)? && self.parent(id)? != *at {
                    return Err(Failure::Broken("ディレクトリの親が、名前を持つ所と違う"));
                }
            }
            if inner != directory.directories {
                return Err(Failure::Broken("中のディレクトリの数"));
            }
            if *at != Tree::ROOT {
                count(&mut holds, directory.parent);
            }
            if node.names == 0 && !directory.is_empty() {
                return Err(Failure::Broken("消されたディレクトリに名前がある"));
            }
            if node.names != 0 && !self.within(*at, Tree::ROOT)? {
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
