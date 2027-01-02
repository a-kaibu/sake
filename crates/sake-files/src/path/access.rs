//! 名前のものにしてよいかの確かめ (`access`)。

use crate::store::Store;
use crate::tree::mounts::Spot;
use crate::tree::{SEARCH, WRITE};
use crate::{Answer, Failure, Files, Kind, Links, Path, Refusal};

impl<S: Store> Files<S> {
    /// 名前のものに `want` の全てをしてよいか。ビットは 4 が読み、2 が書き、1 が実行。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれないか、権限が無ければ `Refusal`
    /// - 後: してよい @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, Path, u16) -> Result<(), Failure>)]
    pub fn may(&mut self, path: Path<'_>, want: u16) -> Answer<()> {
        match self.existing(path, Links::Follow) {
            Ok(spot) => self.may_through(spot, want),
            Err(Failure::Unnamed(what)) => self.permit_unnamed(what, want),
            Err(other) => Err(other),
        }
    }

    /// `spot` を通った繋ぎの旗も合わせて、`want` の全てをしてよいか。
    fn may_through(&self, spot: Spot, want: u16) -> Answer<()> {
        let flags = self.tree.mounts.flags(spot.mount);
        let kind = self.tree.kind(spot.node)?;
        if want & SEARCH != 0 && kind == Kind::File && flags.noexec {
            return Err(Refusal::Denied.into());
        }
        self.tree.permit(spot.node, self.own, want)?;
        if want & WRITE != 0 && matches!(kind, Kind::File | Kind::Directory | Kind::Link) { self.tree.writable(spot.mount) } else { Ok(()) }
    }
}
