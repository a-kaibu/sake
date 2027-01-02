//! プロセスの根を替える (`chroot`)。

use crate::store::Store;
use crate::tree::SEARCH;
use crate::{Answer, Files, Links, Path, Refusal};

impl<S: Store> Files<S> {
    /// 今のプロセスの根を、名前の指すディレクトリにする (`chroot`)。`allowed` は、呼んだプロセスに権限がある。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリでないか、たどる権限が無ければ `Refusal`。その後で、権限が無ければ `Refusal::NotPermitted`
    /// - 後: 根からの名前は名前の指すディレクトリから引き、今のディレクトリは変わらない @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.tree — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    pub fn change_root(&mut self, path: Path<'_>, allowed: bool) -> Answer<()> {
        let spot = self.existing(path, Links::Follow)?;
        self.tree.directory(spot.node)?;
        self.tree.permit(spot.node, self.own, SEARCH)?;
        if !allowed {
            return Err(Refusal::NotPermitted.into());
        }
        let freed = self.tree.root_at(self.tree.process(), Some(spot))?;
        self.discard(freed)
    }

    /// 今のプロセスが `chroot` しているか。
    #[must_use]
    pub fn rooted(&self) -> bool {
        self.tree.root() != self.tree.mounts.top(self.tree.mounts.space_of(self.tree.process()))
    }
}

#[cfg(test)]
mod tests;
