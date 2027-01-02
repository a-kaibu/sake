//! 起動のときからある別の置き場所 (`/proc`、`/dev`、`/dev/shm`、`/sys`)。根の木の上に繋いであり、繋ぎを外しても中身は残る。

use sake_ordered::BTreeMap;

use crate::directory::Directory;
use crate::times::Times;
use crate::{Answer, Identity, Rules};

use super::mounts::{Attached, MountFlags, Point, Spot, first};
use super::node::{Body, Node, Origin};
use super::{NewBody, NodeId, Tree};

/// 起動のときからある置き場所一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Volume {
    /// 始めの名前空間で繋いだ先の、根からの名前。
    path: &'static [u8],
    /// 根と、始めの名前空間の繋ぎ。
    pub(crate) top: Spot,
}

/// 置き場所の根の持ち主と権限と、中のものの作った者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Founding {
    pub(crate) owner: Identity,
    pub(crate) mode: u16,
    pub(crate) origin: Origin,
}

impl Tree {
    /// `path` に空のディレクトリを作り、その上に新しい置き場所を繋ぐ。
    pub(crate) fn found_volume(&mut self, rules: &Rules, path: &'static [u8], Founding { owner, mode, origin }: Founding) -> Answer<()> {
        let point = self.plant(rules, path, NewBody::Directory, owner, owner, mode)?.node;
        let root = self.fresh_number()?;
        let body = Body::Directory(Box::new(Directory::new(root)));
        let node = Node { body, mode, owner, names: 1, times: Times::new(self.now), holds: 0, adoptable: false, origin, unnoted: false, attributes: BTreeMap::new() };
        self.nodes.insert(root, node);
        let id = self.mounts.mount_id();
        self.attach(first(), Attached { id, point: Point::On(point), root, source: Box::default(), flags: MountFlags::default(), locked: false, pinned: MountFlags::default() });
        self.volumes.push(Volume { path, top: Spot { mount: id, node: root } });
        Ok(())
    }

    /// 置き場所の根の全て。
    pub(super) fn volume_roots(&self) -> impl Iterator<Item = NodeId> {
        self.volumes.iter().map(|volume| volume.top.node)
    }

    /// カーネルが `path` をたどり始める所と、そこからの名前。置き場所の中は、繋ぎの有無によらず置き場所の根から。
    pub(crate) fn entrance<'a>(&self, path: &'a [u8]) -> (Spot, &'a [u8]) {
        // (中に繋いだ置き場所は、後に作る)
        for volume in self.volumes.iter().rev() {
            if let Some(rest) = path.strip_prefix(volume.path)
                && (rest.is_empty() || rest.starts_with(b"/"))
            {
                return (volume.top, rest);
            }
        }
        (Spot::ROOT, path)
    }
}
