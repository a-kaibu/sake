//! 作るものの持ち主と、名前の無いファイル。

use sake_ordered::BTreeMap;

use super::node::{Body, Node, Origin};
use crate::times::Times;
use super::{GROUP_RUN, NewBody, NodeId, SET_GROUP, Tree, WRITE};
use crate::{Answer, Failure, Identity, NewGroup, Rules};
use crate::processes::Own;

/// 検索 (ディレクトリの中をたどる) の権限。
const SEARCH: u16 = 1;

impl Tree {
    /// `who` が `parent` に作るものの、グループと権限。
    pub(super) fn inherited(&self, rules: &Rules, who: Identity, parent: NodeId, (body, mode): (&NewBody, u16)) -> Answer<(u32, u16)> {
        let parent = self.node(parent)?;
        Ok(match rules.new_group {
            NewGroup::OfDirectory => (parent.owner.group, mode),
            NewGroup::OfCreator if parent.mode & SET_GROUP == 0 => (who.group, mode),
            NewGroup::OfCreator => (parent.owner.group, match body {
                NewBody::Directory => mode | SET_GROUP,
                NewBody::File if mode & (SET_GROUP | GROUP_RUN) == SET_GROUP | GROUP_RUN && parent.owner.group != who.group => mode & !SET_GROUP,
                NewBody::File | NewBody::Link(_) | NewBody::Magic(_) | NewBody::Device(_) | NewBody::Fifo | NewBody::Socket | NewBody::Told(..) => mode,
            }),
        })
    }

    /// まだ使っていない番号。
    pub(super) fn fresh_number(&mut self) -> Answer<NodeId> {
        let id = NodeId(self.next);
        self.next = self.next.checked_add(1).ok_or(Failure::Broken("番号を使い切った"))?;
        Ok(id)
    }

    /// `parent` の中に作るものの、作った者の分け。繋いだ所の中に作るものは、同じ所に置かれる。
    pub(super) fn child_origin(&self, parent: NodeId) -> Answer<Origin> {
        Ok(match self.node(parent)?.origin {
            Origin::Shared => Origin::Shared,
            Origin::Temporary(number) => Origin::Temporary(number),
            Origin::User | Origin::Devices | Origin::Processes | Origin::Settings | Origin::Descriptors(_) | Origin::Details(_) | Origin::NamespaceLinks | Origin::Namespaces | Origin::Threads | Origin::Thread | Origin::System => Origin::User,
        })
    }

    /// ディレクトリ `at` の下の扱いで、名前の無い空のファイルを作る。`adoptable` なら、後で名前を付けられる。
    ///
    /// # 契約
    /// - 拒む: ディレクトリでなければ `Refusal::NotDirectory`、書いてたどる権限が無ければ `Refusal::Denied`
    /// - 後: どこにも名前の無いファイル。使う側が `hold` するまで残しておけない @test(sake-linux::native processes_behave_like_linux)
    pub(crate) fn create_unnamed(&mut self, rules: &Rules, who: Own, at: NodeId, (mode, adoptable): (u16, bool)) -> Answer<NodeId> {
        self.directory(at)?;
        self.permit(at, who, WRITE | SEARCH)?;
        let (group, mode) = self.inherited(rules, who.identity, at, (&NewBody::File, mode))?;
        let (origin, id) = (self.child_origin(at)?, self.fresh_number()?);
        let owner = Identity { user: who.identity.user, group };
        self.nodes.insert(id, Node { body: Body::File, mode, owner, names: 0, times: Times::new(self.now), holds: 0, adoptable, origin, unnoted: false, attributes: BTreeMap::new() });
        Ok(id)
    }
}
