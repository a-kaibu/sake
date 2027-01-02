//! 名前の無いファイルを作って開く (`O_TMPFILE`)。

use crate::name::Name;
use crate::path::Path;
use crate::program::Program;
use crate::store::Store;
use crate::table::{Opened, Target};
use crate::tree::{End, RIGHTS, SET_GROUP, SET_USER, STICKY};
use crate::{Answer, Files, Refusal};

use super::{LastLink, Open, stored};

/// 名前の無いファイルの作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tmpfile {
    /// 作る権限。umask の分は外れる。
    pub mode: u16,
    /// 後で名前を付けられるか (`O_EXCL` が無い)。
    pub adoptable: bool,
}

impl<S: Store> Files<S> {
    /// ディレクトリ `path` の下の扱いで、名前の無いファイルを作って開く。`how` の作り方と切り詰めは見ない。
    ///
    /// # 契約
    /// - 拒む: 名前がディレクトリでないか、書いてたどる権限が無いか、記述子の数が許さなければ `Refusal`
    /// - 後: 空いていた最も小さい記述子が、リンク数 0 の空のファイルを指す。閉じるまでに名前を付けなければ、内容は捨てる @test(sake-linux::native processes_behave_like_linux)
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing)
    pub fn open_unnamed(&mut self, path: Path<'_>, how: Open, Tmpfile { mode, adoptable }: Tmpfile) -> Answer<i32> {
        self.table.lowest(0)?;
        let found = self.find(path, if how.link == LastLink::Follow { End::Follow } else { End::Keep })?;
        let spot = found.node.ok_or(Refusal::NoEntry)?;
        let directory = spot.node;
        self.tree.writable(spot.mount)?;
        let fd = self.table.lowest(0)?;
        let mode = mode & (RIGHTS | SET_USER | SET_GROUP | STICKY) & !self.own.mask;
        let id = self.tree.create_unnamed(&self.rules, self.own, directory, (mode, adoptable))?;
        self.store.create(id.content()).map_err(stored)?;
        self.tree.hold(id);
        let description = self.table.open(fd, Target::Node(id), Opened { access: how.access, status: how.status, written: false, kept: how.kept }, how.close_on_exec)?;
        self.tree.opened(description, Program { node: spot.at(id), parent: spot, name: Name::unnamed(id.get()), gone: true });
        Ok(fd)
    }
}

#[cfg(test)]
mod tests;
