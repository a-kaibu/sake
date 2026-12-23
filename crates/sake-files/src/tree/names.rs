//! 木の中の名前の付け外しと、名前の探し方。

use crate::name::Name;
use crate::tree::{Collected, NodeId, Tree};
use crate::{Answer, Failure, Refusal};

impl Tree {
    /// `parent` の中の名前を外し、使われなくなれば放す。
    ///
    /// # 契約
    /// - 前: 名前は `parent` にあり、ディレクトリなら空 @caller
    /// - 拒む: 名前が無ければ内部の食い違い
    /// - 後: 名前は無い。放したファイルの番号を返す (内容は呼ぶ側が捨てる)
    /// - 変える: self.nodes, self.program
    /// - 失敗: 変えうる self.nodes — 内部の食い違いのときだけ
    pub(crate) fn unname(&mut self, parent: NodeId, name: &Name) -> Answer<Option<NodeId>> {
        let id = self.directory_mut(parent)?.remove(name).ok_or(Failure::Broken("外す名前が無い"))?;
        let node = self.node_mut(id)?;
        node.names = node.names.checked_sub(1).ok_or(Failure::Broken("名前の数が足りない"))?;
        self.altered(id)?;
        self.written(parent)?;
        if self.is_directory(id)? {
            self.count_out(parent)?;
            self.directory_mut(id)?.lost = Some(name.clone());
        }
        if let Some(program) = self.program.as_mut().filter(|program| program.is(parent, name)) {
            program.gone = true;
        }
        match self.collect(id)? {
            Collected::Directory { parent } => self.release(parent),
            Collected::File => Ok(Some(id)),
            Collected::Nothing => Ok(None),
        }
    }

    /// 中のディレクトリの数を一つ減らす。
    ///
    /// # 契約
    /// - 前: `parent` から、中のディレクトリの名前を外した @caller
    /// - 拒む: 中のディレクトリが無ければ内部の食い違い
    /// - 後: 中のディレクトリの数が一つ少ない
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    fn count_out(&mut self, parent: NodeId) -> Answer<()> {
        let parent = self.directory_mut(parent)?;
        parent.directories = parent.directories.checked_sub(1).ok_or(Failure::Broken("中のディレクトリの数が足りない"))?;
        Ok(())
    }

    /// 在るものに、もう一つの名前を付ける。
    ///
    /// # 契約
    /// - 前: `parent` に `name` は無く、`id` はディレクトリでない @caller
    /// - 拒む: 無いものか、`parent` がディレクトリでなければ `Failure`
    /// - 後: `parent` の `name` が `id` を指し、名前の数が一つ多い
    /// - 変える: self.nodes
    /// - 失敗: 変えうる self.nodes — 内部の食い違いのときだけ
    pub(crate) fn name(&mut self, parent: NodeId, name: Name, id: NodeId) -> Answer<()> {
        let node = self.node_mut(id)?;
        node.names = node.names.saturating_add(1);
        self.directory_mut(parent)?.insert(name, id, None);
        self.altered(id)?;
        self.written(parent)
    }

    /// 名前を付け替える。ディレクトリなら `..` も変える。`place` は、先に外した、置き換える名前の位置。
    ///
    /// # 契約
    /// - 前: `from` の名前はあり、`to` の名前は無い @caller
    /// - 拒む: 元の名前が無いか、行き先がディレクトリでなければ内部の食い違い
    /// - 後: 元の名前は無く、新しい名前が同じものを指す
    /// - 変える: self.nodes, self.program
    /// - 失敗: 変えうる self.nodes — 内部の食い違いのときだけ
    ///
    /// 篩型で絞らない: 位置はどの値でも (行き先のディレクトリが付けたもの)
    #[flux_rs::spec(fn(&mut Self, (NodeId, &Name), (NodeId, Name), Option<i64>) -> Result<(), Failure>)]
    pub(crate) fn rename(&mut self, from: (NodeId, &Name), to: (NodeId, Name), place: Option<i64>) -> Answer<()> {
        let id = self.directory_mut(from.0)?.remove(from.1).ok_or(Failure::Broken("付け替える名前が無い"))?;
        self.directory_mut(to.0)?.insert(to.1.clone(), id, place);
        if let Some(program) = self.program.as_mut().filter(|program| program.is(from.0, from.1)) {
            (program.parent, program.name) = (to.0, to.1);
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

    /// `..` の指すディレクトリ。
    ///
    /// # 契約
    /// - 拒む: ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: `..` の指すもの
    pub(crate) fn parent(&self, id: NodeId) -> Answer<NodeId> {
        Ok(self.directory(id)?.parent)
    }

    /// 根からディレクトリ `id` までの名前。
    ///
    /// # 契約
    /// - 拒む: 消されたディレクトリなら `Refusal::NoEntry`、ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: `/` で始まり、根そのものなら `/` だけ
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ食い違い)
    #[flux_rs::spec(fn(&Self, NodeId) -> Result<Vec<u8>, Failure>)]
    pub(crate) fn path(&self, id: NodeId) -> Answer<Vec<u8>> {
        self.way(id, false)
    }

    /// 根からディレクトリ `id` までの名前。`lost` なら、消されたディレクトリは消したときの名前で示す。
    ///
    /// # 契約
    /// - 拒む: `lost` でなく、消されたディレクトリなら `Refusal::NoEntry`、ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: `/` で始まり、根そのものなら `/` だけ
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ食い違い)
    #[flux_rs::spec(fn(&Self, NodeId, bool) -> Result<Vec<u8>, Failure>)]
    pub(super) fn way(&self, id: NodeId, lost: bool) -> Answer<Vec<u8>> {
        let (mut at, mut names) = (id, Vec::new());
        while at != Tree::ROOT {
            let directory = self.directory(at)?;
            let parent = directory.parent;
            let name = self.directory(parent)?.name_of(at).or(directory.lost.as_ref().filter(|_| lost));
            names.push(name.ok_or(Failure::Refused(Refusal::NoEntry))?);
            at = parent;
        }
        let mut path = Vec::new();
        for name in names.iter().rev() {
            path.push(b'/');
            path.extend_from_slice(name.bytes());
        }
        if path.is_empty() {
            path.push(b'/');
        }
        Ok(path)
    }

    /// ディレクトリ `id` が、`top` かその下にあるか。
    ///
    /// # 契約
    /// - 拒む: ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: `..` をたどって `top` に着けば真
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
}
