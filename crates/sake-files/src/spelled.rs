//! 置き場所に書かれた綴りを聞く。大文字と小文字を区別しない置き場所では、引いた綴りと違うことがある。

use crate::path::Path;
use crate::store::Store;
use crate::tree::{End, Last, Tree};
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
            Last::Named(name) => self.tree.directory(found.parent)?.spelled(&name).map(<[u8]>::to_vec).ok_or(Failure::Refused(Refusal::NoEntry)),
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
        let (mut at, mut names) = (self.tree.current()?, Vec::new());
        while at != Tree::ROOT {
            let parent = self.tree.parent(at)?;
            let directory = self.tree.directory(parent)?;
            let name = directory.name_of(at).ok_or(Failure::Refused(Refusal::NoEntry))?;
            names.push(name.spelled().to_vec());
            at = parent;
        }
        let mut path = Vec::new();
        for name in names.iter().rev() {
            path.push(b'/');
            path.extend_from_slice(name);
        }
        if path.is_empty() {
            path.push(b'/');
        }
        Ok(path)
    }
}
