//! 作成と、リンクの数と持ち主の変更。

use sake_ordered::BTreeMap;

use crate::{Answer, Failure, Identity, NewGroup, Refusal, Rules};
use crate::directory::Directory;
use crate::processes::Own;
use crate::name::Name;
use crate::notice::{Change, Entry};
use crate::times::Times;

use super::{Collected, GROUP_RUN, named, NewBody, NodeId, Reached, SET_GROUP, STICKY, Tree, WRITE};
use super::node::{Body, Found, Node, Origin};

impl Tree {
    /// 名前の導いた、何も無い所に新しいものを置く。
    #[flux_rs::spec(fn(&mut Self, &Rules, Identity, Found, NewBody, u16) -> Result<NodeId, Failure>)]
    pub(crate) fn create(&mut self, rules: &Rules, who: Own, at: Found, body: NewBody, mode: u16) -> Answer<NodeId> {
        let name = named(at.last, Refusal::Exists)?;
        let parent = self.node(at.parent)?;
        if parent.names == 0 {
            return Err(Refusal::NoEntry.into());
        }
        let (group, mode) = match rules.new_group {
            NewGroup::OfDirectory => (parent.owner.group, mode),
            NewGroup::OfCreator if parent.mode & SET_GROUP == 0 => (who.identity.group, mode),
            NewGroup::OfCreator => (parent.owner.group, match body {
                NewBody::Directory => mode | SET_GROUP,
                NewBody::File if mode & (SET_GROUP | GROUP_RUN) == SET_GROUP | GROUP_RUN && parent.owner.group != who.identity.group => mode & !SET_GROUP,
                NewBody::File | NewBody::Link(_) | NewBody::Magic(_) | NewBody::Device(_) | NewBody::Fifo | NewBody::Socket | NewBody::Told(..) => mode,
            }),
        };
        self.permit(at.parent, who, WRITE)?;
        let (parent, directory) = (at.parent, matches!(body, NewBody::Directory));
        let id = self.add((parent, name.clone()), body, Identity { user: who.identity.user, group }, mode)?;
        self.tell_entry(parent, &name, directory, Entry::Created);
        Ok(id)
    }

    /// ディレクトリの空いている名前に、新しいものを置く。
    #[flux_rs::spec(fn(&mut Self, (NodeId, Name), NewBody, Identity, u16) -> Result<NodeId, Failure>)]
    pub(super) fn add(&mut self, at: (NodeId, Name), body: NewBody, owner: Identity, mode: u16) -> Answer<NodeId> {
        let (at, name) = at;
        let id = NodeId(self.next);
        self.next = self.next.checked_add(1).ok_or(Failure::Broken("番号を使い切った"))?;
        let inner = u64::from(matches!(body, NewBody::Directory));
        let body = match body {
            NewBody::File => Body::File,
            NewBody::Link(to) => Body::Link(to),
            NewBody::Magic(magic) => Body::Magic(magic),
            NewBody::Device(device) => Body::Device(device),
            NewBody::Fifo => Body::Fifo,
            NewBody::Socket => Body::Socket,
            NewBody::Told(told) => Body::Told(told),
            NewBody::Directory => {
                self.hold(at);
                Body::Directory(Box::new(Directory::new(at)))
            }
        };
        // (繋いだ所の中に作るものは、同じ所に置かれる)
        let origin = match self.node(at)?.origin {
            Origin::Shared => Origin::Shared,
            Origin::User | Origin::Devices | Origin::Processes | Origin::Settings | Origin::Descriptors(_) | Origin::NamespaceLinks | Origin::Namespaces => Origin::User,
        };
        self.nodes.insert(id, Node { body, mode, owner, names: 1, times: Times::new(self.now), holds: 0, origin, unnoted: false, attributes: BTreeMap::new() });
        self.written(at)?;
        let parent = self.directory_mut(at)?;
        parent.insert(name, id, None);
        parent.directories = parent.directories.saturating_add(inner);
        Ok(id)
    }

    /// もう一つの名前を付けられるか。
    pub(crate) fn linkable(&self, id: NodeId) -> Answer<()> {
        self.plain(id)?;
        if self.is_directory(id)? { Err(Refusal::NotPermitted.into()) } else { Ok(()) }
    }

    /// `parent` に新しい名前を入れてよいか (Linux の順)。
    pub(crate) fn enterable(&self, parent: NodeId, who: Own) -> Answer<()> {
        if self.node(parent)?.names == 0 {
            return Err(Refusal::NoEntry.into());
        }
        self.permit(parent, who, WRITE)
    }

    /// `parent` の中の `id` の名前を外してよいか (Linux の順)。
    pub(crate) fn removable(&self, parent: NodeId, id: NodeId, who: Own) -> Answer<()> {
        self.permit(parent, who, WRITE)?;
        let parent = self.node(parent)?;
        let own = who.identity.user == parent.owner.user || who.identity.user == self.node(id)?.owner.user;
        if parent.mode & STICKY != 0 && !own { Err(Refusal::NotPermitted.into()) } else { Ok(()) }
    }

    /// 使っている数を増やす。
    pub(crate) fn hold(&mut self, id: NodeId) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.holds = node.holds.saturating_add(1);
        }
    }

    /// 使い終える。名前も使っているものも無くなれば放し、ディレクトリなら `..` を使い終える。
    pub(crate) fn release(&mut self, id: NodeId) -> Answer<Option<NodeId>> {
        let mut at = id;
        loop {
            let node = self.node_mut(at)?;
            node.holds = node.holds.checked_sub(1).ok_or(Failure::Broken("使っていないものを使い終えた"))?;
            match self.collect(at)? {
                Collected::Directory { parent } => at = parent,
                Collected::File => return Ok(Some(at)),
                Collected::Nothing => return Ok(None),
            }
        }
    }

    /// 名前も使っているものも無ければ放す。
    pub(super) fn collect(&mut self, id: NodeId) -> Answer<Collected> {
        let node = self.node(id)?;
        if node.names != 0 || node.holds != 0 {
            return Ok(Collected::Nothing);
        }
        let collected = match &node.body {
            Body::File => Collected::File,
            Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => Collected::Nothing,
            Body::Directory(directory) => Collected::Directory { parent: directory.parent },
        };
        self.tell_alone(id, Change::Destroyed)?;
        self.nodes.remove(&id);
        Ok(collected)
    }

    /// 権限を変える。
    #[flux_rs::spec(fn(&mut Self, &Reached, u16) -> Result<(), Failure>)]
    pub(crate) fn set_mode(&mut self, reached: &Reached, mode: u16) -> Answer<()> {
        self.node_mut(reached.node)?.mode = mode;
        self.altered(reached.node)?;
        self.tell(reached, Change::Attributes)
    }

    /// 属性 `name` を `value` にする。`None` なら除く。
    pub(crate) fn keep_attribute(&mut self, reached: &Reached, name: &[u8], value: Option<&[u8]>) -> Answer<()> {
        let attributes = &mut self.node_mut(reached.node)?.attributes;
        match value {
            Some(value) => attributes.insert(name.into(), value.into()),
            None => attributes.remove(name),
        };
        self.altered(reached.node)?;
        self.tell(reached, Change::Attributes)
    }

    /// 持ち主とグループと権限を変える。
    pub(crate) fn set_owner(&mut self, reached: &Reached, owner: Identity, mode: u16) -> Answer<()> {
        let node = self.node_mut(reached.node)?;
        node.owner = owner;
        node.mode = mode;
        self.altered(reached.node)?;
        self.tell(reached, Change::Attributes)
    }

    /// 内容を変える操作が、実行すると持ち主やグループになる印を外す。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 権限は `mode`。時刻は、内容を変える操作が自分で残すので、変わらない @test(resizing_to_the_same_length_matches_linux)
    #[flux_rs::spec(fn(&mut Self, NodeId, u16) -> Result<(), Failure>)]
    pub(crate) fn strip(&mut self, id: NodeId, mode: u16) -> Answer<()> {
        self.node_mut(id)?.mode = mode;
        Ok(())
    }
}
