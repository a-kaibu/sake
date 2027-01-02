//! 在るものを別の所に繋ぐ (bind) と、繋いだ所の根のある所。

use crate::{Answer, Failure, Refusal};
use crate::name::Name;

use super::mounts::{Attached, MountId, Spot};
use super::names::joined;
use super::node::Body;
use super::{NodeId, Tree};

/// 中の繋ぎも一緒に写すか (`MS_REC`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recursion {
    /// 指した所だけ。
    Single,
    /// 下に繋いだ所も全て。
    Recursive,
}

impl Tree {
    /// `source` の指すものを `point` にも繋ぐ。どちらも、ディレクトリか、どちらもそうでないか。
    pub(crate) fn bind(&mut self, source: Spot, point: Spot, recursion: Recursion) -> Answer<()> {
        let space = self.mounts.space_of(self.process);
        let table = self.mounts.table(space);
        // (他の名前空間の繋ぎや、外した繋ぎの中からは写せず、そこへは繋げない)
        let present = |mount: MountId| mount == MountId::BUILT || table.iter().any(|attached| attached.id == mount);
        if !present(source.mount) || !present(point.mount) {
            return Err(Refusal::Invalid.into());
        }
        let (origin, flags, locked) = match table.iter().find(|attached| attached.id == source.mount) {
            Some(attached) => (attached.source.clone(), attached.flags, attached.locked),
            None => (Box::default(), super::mounts::MountFlags::default(), false),
        };
        let inside = self.beneath(space, source)?;
        // (外せない繋ぎを残して、下の見えるようになる写しは作れない)
        if recursion == Recursion::Single && inside.iter().any(|attached| attached.locked) {
            return Err(Refusal::Invalid.into());
        }
        // (名前空間の節の `mountinfo` の行は、種類の名前と番号を根の欄に持つ)
        if let Body::Namespace(_) = self.node(source.node)?.body {
            return Err(Failure::Unmeasured(crate::Case::Processes));
        }
        // (起動のときからある `/proc` などは、繋ぎの表に無い。中に含む所を写すと、Linux と違う見え方になる)
        if self.holds_built_volumes(source.node)? {
            return Err(Failure::Unmeasured(crate::Case::Processes));
        }
        if self.is_directory(source.node)? != self.is_directory(point.node)? {
            return Err(Refusal::NotDirectory.into());
        }
        let id = self.mounts.mount_id();
        self.attach(space, Attached { id, point, root: source.node, source: origin, flags, locked });
        if recursion == Recursion::Single {
            return Ok(());
        }
        let mut renamed = vec![(source.mount, id)];
        for mut attached in inside {
            // (写す元の直下は新しい繋ぎに、その中は写した繋ぎに繋ぐ)
            let Some(&(_, outer)) = renamed.iter().rev().find(|(old, _)| *old == attached.point.mount) else { continue };
            let copy = self.mounts.mount_id();
            renamed.push((attached.id, copy));
            attached.id = copy;
            attached.point.mount = outer;
            self.attach(space, attached);
        }
        Ok(())
    }

    /// 繋ぎを表に足し、繋いだ先と根を使う。
    pub(super) fn attach(&mut self, space: u32, attached: Attached) {
        self.hold(attached.point.node);
        self.hold(attached.root);
        self.mounts.attach(space, attached);
    }

    /// `top` の下に繋いだ繋ぎを、中の中も含めて、繋いだ順に。
    fn beneath(&self, space: u32, top: Spot) -> Answer<Vec<Attached>> {
        let mut mounts = vec![];
        let mut found = Vec::new();
        for attached in self.mounts.table(space) {
            let direct = attached.point.mount == top.mount && self.lies_under(attached.point.node, top.node)?;
            if direct || mounts.contains(&attached.point.mount) {
                mounts.push(attached.id);
                found.push(attached.clone());
            }
        }
        Ok(found)
    }

    /// `top` の下に、起動のときからある別の置き場所があるか。
    fn holds_built_volumes(&self, top: NodeId) -> Answer<bool> {
        for (&id, node) in &self.nodes {
            let Body::Directory(directory) = &node.body else { continue };
            let parent = directory.parent;
            if id != top && parent != id && crate::Mounted::holding(node) != crate::Mounted::holding(self.node(parent)?) && self.lies_under(id, top)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `node` が、同じ置き場所の中で `top` かその下にあるか。
    fn lies_under(&self, node: NodeId, top: NodeId) -> Answer<bool> {
        let mut at = node;
        while at != top {
            let Some((parent, _)) = self.holder(at)? else { return Ok(false) };
            at = parent;
        }
        Ok(true)
    }

    /// `node` のあるディレクトリと、その中の名前。根と、名前の無いものは無い。
    pub(crate) fn holder(&self, node: NodeId) -> Answer<Option<(NodeId, Option<Name>)>> {
        if let Body::Directory(directory) = &self.node(node)?.body {
            let parent = directory.parent;
            if parent == node {
                return Ok(None);
            }
            return Ok(Some((parent, self.directory(parent)?.name_of(node).cloned())));
        }
        // (ディレクトリでないものは親を覚えないので、名前を持つディレクトリを探す)
        for (&id, held) in &self.nodes {
            let Body::Directory(directory) = &held.body else { continue };
            if let Some(name) = directory.name_of(node) {
                return Ok(Some((id, Some(name.clone()))));
            }
        }
        Ok(None)
    }

    /// `node` の、その置き場所の根からの名前 (`mountinfo` の root の欄)。消したものは前の名前。
    pub(crate) fn path_in_volume(&self, node: NodeId) -> Answer<Vec<u8>> {
        let volume = crate::Mounted::holding(self.node(node)?);
        let (mut at, mut names) = (node, Vec::new());
        while let Some((parent, name)) = self.holder(at)? {
            if crate::Mounted::holding(self.node(parent)?) != volume {
                break;
            }
            let lost = match &self.node(at)?.body {
                Body::Directory(directory) => directory.lost.clone(),
                Body::File | Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => None,
            };
            names.push(name.or(lost).ok_or(Failure::Refused(Refusal::NoEntry))?);
            at = parent;
        }
        Ok(joined(&names))
    }
}
