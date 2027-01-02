//! ものを引いた所と、知らせの記録。内容や様子を変える木の操作は、引いた所を受け取る。

use super::mounts::MountId;
use super::{NodeId, Tree};
use super::mounts::Spot;
use crate::name::Name;
use crate::notice::{Change, Entry, Notice, Under};
use crate::program::Program;
use crate::tree::{Found, Last};
use crate::{Answer, Failure, FileId};

/// たどって着いたものと、引いた名前。根には名前が無い。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reached {
    pub(crate) node: NodeId,
    /// 着くのに通った繋ぎ (知らせだけに使うものは、始めの繋ぎ)。
    pub(crate) mount: MountId,
    under: Option<Program>,
}

impl Reached {
    /// 引いた名前の分かるもの。
    pub(crate) fn by(program: &Program) -> Reached {
        Reached { node: program.node.node, mount: program.node.mount, under: Some(program.clone()) }
    }
}

impl Tree {
    /// 名前の導いた、在るもの。
    pub(crate) fn reached(&self, found: &Found) -> Answer<Reached> {
        let spot = found.node.ok_or(Failure::Refused(crate::Refusal::NoEntry))?;
        let node = spot.node;
        match &found.last {
            Last::Named(name) if !self.is_directory(node)? => Ok(Reached { node, mount: spot.mount, under: Some(Program { node: spot, parent: found.parent, name: name.clone(), gone: false }) }),
            Last::Program(program) | Last::Opened(program) => Ok(Reached::by(program)),
            Last::Named(_) | Last::Here | Last::Up | Last::Root | Last::Long(_) | Last::Unusable => self.about(spot),
        }
    }

    /// 名前を知らずに持っているもの。ディレクトリなら、今の (消したものは前の) 名前を引く。
    pub(crate) fn about(&self, spot: Spot) -> Answer<Reached> {
        let node = spot.node;
        if node == Tree::ROOT || !self.is_directory(node)? {
            return Ok(Reached { node, mount: spot.mount, under: None });
        }
        let directory = self.directory(node)?;
        let parent = directory.parent;
        let under = match self.directory(parent)?.name_of(node) {
            Some(name) => Some(Program { node: spot, parent: spot.at(parent), name: name.clone(), gone: false }),
            None => directory.lost.as_ref().map(|name| Program { node: spot, parent: spot.at(parent), name: name.clone(), gone: true }),
        };
        Ok(Reached { node, mount: spot.mount, under })
    }

    /// 開いたもの `description` の指す `node`。
    pub(crate) fn reached_open(&self, description: u64, node: NodeId) -> Answer<Reached> {
        match self.opening(description) {
            Some(program) if program.node.node == node => Ok(Reached::by(program)),
            Some(_) | None => self.about(self.mounts.opened_at(description, node)),
        }
    }

    /// 知らせを残すかを決める。
    pub(crate) fn listen(&mut self, on: bool) {
        match (on, &self.notices) {
            (true, None) => self.notices = Some(Vec::new()),
            (false, _) => self.notices = None,
            (true, Some(_)) => {}
        }
    }

    pub(crate) fn take_notices(&mut self) -> Vec<Notice> {
        match &mut self.notices {
            Some(notices) => std::mem::take(notices),
            None => Vec::new(),
        }
    }

    /// `reached` に `change` が起きた。
    pub(crate) fn tell(&mut self, reached: &Reached, change: Change) -> Answer<()> {
        if self.notices.is_none() {
            return Ok(());
        }
        let directory = self.is_directory(reached.node)?;
        let under = reached.under.as_ref().map(|program| Under { directory: FileId(program.parent.node), name: program.name.spelled().to_vec(), unlinked: program.gone });
        self.keep(Notice::Object { file: FileId(reached.node), directory, under, change });
        Ok(())
    }

    /// ものそのものだけに `change` が起きた (ディレクトリの中の出来事にはしない)。
    pub(crate) fn tell_alone(&mut self, node: NodeId, change: Change) -> Answer<()> {
        self.tell(&Reached { node, mount: MountId::BUILT, under: None }, change)
    }

    /// ディレクトリ `parent` の中の名前 `name` (指すのは `of_directory`) に `entry` が起きた。
    pub(crate) fn tell_entry(&mut self, parent: NodeId, name: &Name, of_directory: bool, entry: Entry) {
        if self.notices.is_some() {
            self.keep(Notice::Entry { directory: FileId(parent), name: name.spelled().to_vec(), of_directory, entry });
        }
    }

    fn keep(&mut self, notice: Notice) {
        if let Some(notices) = &mut self.notices {
            notices.push(notice);
        }
    }

    /// 次の付け替えの番号。
    pub(crate) const fn cookie(&mut self) -> u32 {
        self.cookie = self.cookie.wrapping_add(1);
        self.cookie
    }
}
