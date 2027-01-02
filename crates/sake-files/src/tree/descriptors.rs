//! 木の中の `/proc/<番号>/fd` と `fdinfo` と、開いたものを引いた名前。

use sake_ordered::BTreeMap;

use crate::name::Name;
use crate::processes::Process;
use crate::program::Program;
use crate::table::Access;
use crate::tree::{Body, Held, Magic, NewBody, NodeId, Origin, Told, Tree};
use crate::{Answer, Failure, Identity, Rules};

/// 記述子の番号 `fd` の列挙の位置は `fd + FIRST_DESCRIPTOR` (Linux の `proc_readfd`)。
const FIRST_DESCRIPTOR: i64 = 2;
/// `fd` のディレクトリの権限。
const DIRECTORY: u16 = 0o500;
/// 読める向きのリンクの権限。
const READS: u16 = 0o500;
/// 書ける向きのリンクの権限。
const WRITES: u16 = 0o300;
/// `fdinfo` のディレクトリと、その中のファイルの権限。
const DETAILS_DIRECTORY: u16 = 0o555;
const DETAILS_FILE: u16 = 0o444;

/// 記述子を並べるディレクトリの中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Listing {
    /// `fd`: 開いたものへのリンク。
    Links,
    /// `fdinfo`: 開いたものの様子のファイル。
    Details,
}

impl Listing {
    /// 番号 `fd` の名前の中身と権限。
    const fn entry(self, process: Process, (fd, held, access): (i32, Held, Access)) -> (Body, u16) {
        match self {
            Listing::Links => (Body::Magic(Magic::Descriptor(held)), link_mode(access)),
            Listing::Details => (Body::Told(Told::Descriptor(process, fd)), DETAILS_FILE),
        }
    }
}

/// `fd` のディレクトリの名前の並べ方。
pub(super) fn place_of_descriptor(text: &[u8]) -> Answer<i64> {
    let number = std::str::from_utf8(text).ok().and_then(|text| text.parse::<i32>().ok()).ok_or(Failure::Broken("記述子の名前が番号でない"))?;
    Ok(FIRST_DESCRIPTOR.saturating_add(number.into()))
}

/// リンクの権限。開いた向きで決まる。
const fn link_mode(access: Access) -> u16 {
    let read = if access.reads() { READS } else { 0 };
    let write = if access.writes() { WRITES } else { 0 };
    read | write
}

impl Tree {
    /// 名前 `path` に、`process` の空の `fd` か `fdinfo` のディレクトリを置く。
    pub(crate) fn plant_descriptors(&mut self, rules: &Rules, path: &[u8], (process, listing): (Process, Listing), system: Identity, owner: Identity) -> Answer<NodeId> {
        let (mode, origin) = match listing {
            Listing::Links => (DIRECTORY, Origin::Descriptors(process)),
            Listing::Details => (DETAILS_DIRECTORY, Origin::Details(process)),
        };
        let directory = self.plant(rules, path, NewBody::Directory, system, owner, mode)?.node.node;
        self.node_mut(directory)?.origin = origin;
        self.descriptor_directories.insert(directory, process);
        self.settled = None;
        Ok(directory)
    }

    /// `fd` のディレクトリ `directory` を忘れる。先に [`Tree::fill_descriptors`] か [`Tree::fill_directory`] で空にする。
    pub(crate) fn drop_descriptors(&mut self, directory: NodeId) {
        self.descriptor_directories.remove(&directory);
    }

    /// `fd` のディレクトリを持つプロセス。
    pub(crate) fn descriptor_processes(&self) -> Vec<Process> {
        let mut processes = Vec::new();
        for process in self.descriptor_directories.values() {
            if !processes.contains(process) {
                processes.push(*process);
            }
        }
        processes
    }

    /// 並びが、表の変更の数 `changes` のときのものか。
    pub(crate) fn settled(&self, changes: u64) -> bool {
        // (`fd` のディレクトリが無ければ、作り直すものも無い。macOS はいつもこちら)
        self.descriptor_directories.is_empty() || self.settled == Some(changes)
    }

    /// 並びは、表の変更の数 `changes` のときのもの。
    pub(crate) const fn settle(&mut self, changes: u64) {
        self.settled = Some(changes);
    }

    /// `process` の全ての `fd` のディレクトリを、記述子の並び `list` に合わせる。
    pub(crate) fn fill_descriptors(&mut self, rules: &Rules, process: Process, owner: Identity, list: &[(i32, Held, Access)]) -> Answer<()> {
        let mut directories = Vec::new();
        for (directory, holder) in &self.descriptor_directories {
            if *holder == process {
                directories.push(*directory);
            }
        }
        for directory in directories {
            self.fill_directory(rules, directory, owner, list)?;
        }
        Ok(())
    }

    /// `fd` のディレクトリ `directory` を、記述子の並び `list` に合わせる。変わらないリンクは残す。
    pub(crate) fn fill_directory(&mut self, rules: &Rules, directory: NodeId, owner: Identity, list: &[(i32, Held, Access)]) -> Answer<()> {
        let (listing, process) = match self.node(directory)?.origin {
            Origin::Descriptors(process) => (Listing::Links, process),
            Origin::Details(process) => (Listing::Details, process),
            Origin::User | Origin::Shared | Origin::Devices | Origin::Processes | Origin::Settings | Origin::NamespaceLinks | Origin::Namespaces | Origin::Threads | Origin::Thread | Origin::System | Origin::Temporary(_) => {
                return Err(Failure::Broken("記述子を並べないディレクトリ"));
            }
        };
        self.node_mut(directory)?.owner = owner;
        let mut wanted = BTreeMap::new();
        for &(fd, held, access) in list {
            wanted.insert(Name::decimal(fd), listing.entry(process, (fd, held, access)));
        }
        let mut present = Vec::new();
        for ((_, name), node) in self.directory(directory)?.hashed() {
            present.push((name.clone(), node));
        }
        for (name, node) in present {
            let there = self.node(node)?;
            let same = wanted.get(&name).is_some_and(|(body, mode)| there.body == *body && there.mode == *mode);
            if same {
                wanted.remove(&name);
            } else {
                self.unname(directory, &name, rules.reading)?;
            }
        }
        for (name, (body, mode)) in wanted {
            let new = match body {
                Body::Magic(magic) => NewBody::Magic(magic),
                Body::Told(told) => NewBody::Told(told),
                Body::File | Body::Directory(_) | Body::Link(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Namespace(_) => return Err(Failure::Broken("記述子の名前でない中身")),
            };
            let node = self.add((directory, name), new, owner, mode)?;
            self.node_mut(node)?.origin = Origin::Processes;
        }
        Ok(())
    }

    /// 開いたもの `description` を、名前 `reference` で引いた。
    pub(crate) fn opened(&mut self, description: u64, reference: Program) {
        self.hold(reference.node.node);
        self.hold(reference.parent.node);
        self.mounts.opened(description, reference.node.mount);
        self.openings.insert(description, reference);
    }

    /// 開いたもの `description` を引いた名前。
    pub(crate) fn opening(&self, description: u64) -> Option<&Program> {
        self.openings.get(&description)
    }

    /// 開いたもの `description` が無くなった。使い終えて空いたファイルを返す。
    pub(crate) fn closed(&mut self, description: u64) -> Answer<Vec<NodeId>> {
        let mut freed = Vec::new();
        self.mounts.closed(description);
        if let Some(reference) = self.openings.remove(&description) {
            freed.extend(self.release(reference.parent.node)?);
            freed.extend(self.release(reference.node.node)?);
        }
        Ok(freed)
    }

    /// 開いたものの引いた名前の使っているもの。
    pub(crate) fn named_openings(&self) -> Vec<NodeId> {
        let mut used = Vec::new();
        for reference in self.openings.values() {
            used.extend(reference.uses());
        }
        used
    }
}
