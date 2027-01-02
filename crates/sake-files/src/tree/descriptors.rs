//! 木の中の `/proc/<番号>/fd` と、開いたものを引いた名前。

use sake_ordered::BTreeMap;

use crate::name::Name;
use crate::processes::Process;
use crate::program::Program;
use crate::table::Access;
use crate::tree::{Body, Held, Magic, NewBody, NodeId, Origin, Tree};
use crate::{Answer, Failure, Identity, Rules};

/// 記述子の番号 `fd` の列挙の位置は `fd + FIRST_DESCRIPTOR` (Linux の `proc_readfd`)。
const FIRST_DESCRIPTOR: i64 = 2;
/// `fd` のディレクトリの権限。
const DIRECTORY: u16 = 0o500;
/// 読める向きのリンクの権限。
const READS: u16 = 0o500;
/// 書ける向きのリンクの権限。
const WRITES: u16 = 0o300;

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
    /// 名前 `path` に、`process` の空の `fd` のディレクトリを置く。
    pub(crate) fn plant_descriptors(&mut self, rules: &Rules, path: &[u8], process: Process, system: Identity, owner: Identity) -> Answer<()> {
        let directory = self.plant(rules, path, NewBody::Directory, system, owner, DIRECTORY)?.node;
        self.node_mut(directory)?.origin = Origin::Descriptors(process);
        self.descriptor_directories.insert(directory, process);
        self.settled = None;
        Ok(())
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
        self.node_mut(directory)?.owner = owner;
        let mut wanted = BTreeMap::new();
        for &(fd, held, access) in list {
            wanted.insert(Name::decimal(fd), (held, link_mode(access)));
        }
        let mut present = Vec::new();
        for ((_, name), node) in self.directory(directory)?.hashed() {
            present.push((name.clone(), node));
        }
        for (name, node) in present {
            let there = self.node(node)?;
            let same = wanted.get(&name).is_some_and(|&(held, mode)| there.body == Body::Magic(Magic::Descriptor(held)) && there.mode == mode);
            if same {
                wanted.remove(&name);
            } else {
                self.unname(directory, &name, rules.reading)?;
            }
        }
        for (name, (held, mode)) in wanted {
            let node = self.add((directory, name), NewBody::Magic(Magic::Descriptor(held)), owner, mode)?;
            self.node_mut(node)?.origin = Origin::Processes;
        }
        Ok(())
    }

    /// 開いたもの `description` を、名前 `reference` で引いた。
    pub(crate) fn opened(&mut self, description: u64, reference: Program) {
        self.hold(reference.node);
        self.hold(reference.parent);
        self.openings.insert(description, reference);
    }

    /// 開いたもの `description` を引いた名前。
    pub(crate) fn opening(&self, description: u64) -> Option<&Program> {
        self.openings.get(&description)
    }

    /// 開いたもの `description` が無くなった。使い終えて空いたファイルを返す。
    pub(crate) fn closed(&mut self, description: u64) -> Answer<Vec<NodeId>> {
        let mut freed = Vec::new();
        if let Some(reference) = self.openings.remove(&description) {
            freed.extend(self.release(reference.parent)?);
            freed.extend(self.release(reference.node)?);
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
