//! 置き場所に書かれた綴りを聞く。大文字と小文字を区別しない置き場所では、引いた綴りと違うことがある。

use crate::path::Path;
use crate::store::Store;
use crate::tree::{End, Last};
use crate::{Answer, Case, Failure, Files, Refusal};

impl<S: Store> Files<S> {
    /// `path` の最後の名前の、置き場所に書かれた綴り。
    ///
    /// # 契約
    /// - 拒む: 無ければ `Refusal::NoEntry`、最後が普通の名前でなければ `Failure::Unmeasured` @test(sake-files::spelled the_disk_keeps_the_spelling)
    /// - 後: 付けたときの綴り。最後のリンクはたどらない @test(sake-files::spelled the_disk_keeps_the_spelling)
    pub fn spelling(&mut self, path: Path<'_>) -> Answer<Vec<u8>> {
        let found = self.find(path, End::Keep)?;
        match found.last {
            Last::Named(name) => self.tree.directory(found.parent.node)?.spelled(&name).map(<[u8]>::to_vec).ok_or(Failure::Refused(Refusal::NoEntry)),
            Last::Unusable => Err(Failure::Refused(Refusal::NoEntry)),
            Last::Here | Last::Up | Last::Root | Last::Long(_) | Last::Program(_) | Last::Opened(_) => Err(Failure::Unmeasured(Case::NameBytes)),
        }
    }

    /// 根から今のディレクトリまでの、書かれた綴りの道。
    ///
    /// # 契約
    /// - 拒む: 消されたディレクトリなら `Refusal::NoEntry` @test(sake-files::spelled the_disk_keeps_the_spelling)
    /// - 後: `/` で始まる @test(sake-files::spelled the_disk_keeps_the_spelling)
    pub fn current_spelling(&self) -> Answer<Vec<u8>> {
        Ok(self.tree.way_in(self.tree.mounts.top(self.tree.mounts.space_of(self.tree.process())), self.tree.current()?, false)?.path)
    }
}
