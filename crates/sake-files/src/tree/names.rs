//! 木の中の名前の付け外しと、名前の探し方。

use crate::tree::Origin;
use crate::name::Name;
use crate::tree::{Collected, NodeId, Tree};
use crate::{Answer, Failure, Reading, Refusal};

/// 名前と、それが根の下にあるか。
pub(crate) struct Way {
    pub(crate) path: Vec<u8>,
    pub(crate) inside: bool,
}

impl Tree {
    /// `parent` の中の名前を外し、使われなくなれば放す。
    /// ディレクトリ `parent` の名前 `name` の指す節。
    pub(crate) fn entry_of(&self, parent: NodeId, name: &Name) -> Answer<Option<NodeId>> {
        Ok(self.directory(parent)?.entry(name))
    }

    /// 節 `id` に、まだ名前があるか。
    pub(crate) fn is_named(&self, id: NodeId) -> bool {
        self.node(id).is_ok_and(|node| node.names > 0)
    }

    pub(crate) fn unname(&mut self, parent: NodeId, name: &Name, reading: Reading) -> Answer<Option<NodeId>> {
        let id = self.directory_mut(parent)?.remove(name).ok_or(Failure::Broken("外す名前が無い"))?;
        let node = self.node_mut(id)?;
        node.names = node.names.checked_sub(1).ok_or(Failure::Broken("名前の数が足りない"))?;
        // (macOS は、消したディレクトリの時刻を変えない)
        if !(reading == Reading::Deferred && self.is_directory(id)?) {
            self.altered(id)?;
        }
        self.written(parent)?;
        self.uncover(id)?;
        if self.is_directory(id)? {
            self.count_out(parent)?;
            self.directory_mut(id)?.lost = Some(name.clone());
        }
        for program in self.programs.values_mut().chain(self.openings.values_mut()) {
            if program.is(parent, name) {
                program.gone = true;
            }
        }
        match self.collect(id)? {
            Collected::Directory { parent } => self.release(parent),
            Collected::File => Ok(Some(id)),
            Collected::Nothing => Ok(None),
        }
    }

    /// 中のディレクトリの数を一つ減らす。
    fn count_out(&mut self, parent: NodeId) -> Answer<()> {
        let parent = self.directory_mut(parent)?;
        parent.directories = parent.directories.checked_sub(1).ok_or(Failure::Broken("中のディレクトリの数が足りない"))?;
        Ok(())
    }

    /// 在るものに、もう一つの名前を付ける。
    pub(crate) fn name(&mut self, parent: NodeId, name: Name, id: NodeId) -> Answer<()> {
        let node = self.node_mut(id)?;
        node.names = node.names.saturating_add(1);
        node.adoptable = false;
        self.directory_mut(parent)?.insert(name, id, None);
        self.altered(id)?;
        self.written(parent)
    }

    /// 名前を付け替える。ディレクトリなら `..` も変える。`place` は、先に外した、置き換える名前の位置。
    #[flux_rs::spec(fn(&mut Self, (NodeId, &Name), (NodeId, Name), Option<i64>) -> Result<(), Failure>)]
    pub(crate) fn rename(&mut self, from: (NodeId, &Name), to: (NodeId, Name), place: Option<i64>) -> Answer<()> {
        let id = self.directory_mut(from.0)?.remove(from.1).ok_or(Failure::Broken("付け替える名前が無い"))?;
        self.directory_mut(to.0)?.insert(to.1.clone(), id, place);
        let mut moved = 0_usize;
        for program in self.programs.values_mut().chain(self.openings.values_mut()) {
            if program.is(from.0, from.1) {
                (program.parent, program.name) = (to.0, to.1.clone());
                moved = moved.saturating_add(1);
            }
        }
        for _ in 0..moved {
            self.hold(to.0);
            self.release(from.0)?;
        }
        self.altered(id)?;
        self.written(from.0)?;
        self.written(to.0)?;
        if self.is_directory(id)? {
            self.count_out(from.0)?;
            let into = self.directory_mut(to.0)?;
            into.directories = into.directories.saturating_add(1);
            self.directory_mut(id)?.parent = to.0;
            self.hold(to.0);
            self.release(from.0)?;
        }
        Ok(())
    }

    /// 今の名前空間で `..` の指すディレクトリ。
    pub(crate) fn parent(&self, id: NodeId) -> Answer<NodeId> {
        self.parent_in(self.mounts.space_of(self.process), id)
    }

    /// 名前空間 `space` で `..` の指すディレクトリ。繋いだ所の根の上は、繋いだ先の上。
    pub(crate) fn parent_in(&self, space: u32, id: NodeId) -> Answer<NodeId> {
        let mut at = id;
        while let Some(point) = self.mounts.covered(space, at) {
            at = point;
        }
        Ok(self.mounts.cross(space, self.own_directory(at)?.parent))
    }

    /// 根からディレクトリ `id` までの名前。大文字と小文字を区別しない所でも、書かれた綴り。
    pub(crate) fn path(&self, id: NodeId) -> Answer<Vec<u8>> {
        self.way(id, false)
    }

    /// 根からディレクトリ `id` までの名前。`lost` なら、消されたディレクトリは消したときの名前で示す。
    pub(super) fn way(&self, id: NodeId, lost: bool) -> Answer<Vec<u8>> {
        let names = self.way_in((self.mounts.space_of(self.process), self.root()), id, lost)?;
        Ok(names.path)
    }

    /// 名前空間 `space` で、根 `root` のプロセスから見た `id` の名前。
    pub(crate) fn way_in(&self, (space, root): (u32, NodeId), id: NodeId, lost: bool) -> Answer<Way> {
        let (mut at, mut names) = (id, Vec::new());
        // (根の下なら根からの名前、外なら本当の根からの名前)
        while at != root && at != Tree::ROOT {
            // (繋いだ所の根は、繋いだ先の名前で呼ぶ)
            if let Some(point) = self.mounts.covered(space, at) {
                at = point;
                continue;
            }
            let parent = self.own_directory(at)?.parent;
            let name = self.directory(parent)?.name_of(at).or(self.directory(at)?.lost.as_ref().filter(|_| lost));
            names.push(name.ok_or(Failure::Refused(Refusal::NoEntry))?);
            at = parent;
        }
        let mut path = Vec::new();
        for name in names.iter().rev() {
            path.push(b'/');
            path.extend_from_slice(name.spelled());
        }
        if path.is_empty() {
            path.push(b'/');
        }
        Ok(Way { path, inside: at == root })
    }

    /// ディレクトリ `id` が、`top` かその下にあるか。
    pub(crate) fn within(&self, id: NodeId, top: NodeId) -> Answer<bool> {
        let mut at = id;
        while at != top {
            let parent = self.parent(at)?;
            if parent == at {
                return Ok(false);
            }
            at = parent;
        }
        Ok(true)
    }

    /// `id` が `/proc` と、カーネルが見せる名前空間の中のものか。
    pub(crate) fn on_proc(&self, id: NodeId) -> Answer<bool> {
        Ok(match self.node(id)?.origin {
            Origin::Processes | Origin::Settings | Origin::Descriptors(_) | Origin::Details(_) | Origin::NamespaceLinks | Origin::Namespaces | Origin::Threads | Origin::Thread => true,
            Origin::User | Origin::Shared | Origin::Devices | Origin::System | Origin::Temporary(_) => false,
        })
    }
}
