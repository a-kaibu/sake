//! ホストが渡すもの (動的リンカと共有ライブラリ、ゲストに読ませるファイル) を、木に置く。どの OS の層にも依らない。

use crate::store::Store;
use crate::{Answer, Files, Identity, Kind, Path};

/// 置いたファイルとディレクトリの権限: 持ち主だけが書けて、誰でも読めて実行できる。
const PLACED_MODE: u16 = 0o755;

/// ホストが渡すもの。
#[derive(Clone, Copy, Debug)]
pub enum Hosted<'a> {
    /// ディレクトリ。
    Folder,
    /// 誰でも読めて実行できるファイルと、その内容。
    Program(&'a [u8]),
    /// シンボリックリンクと、指す名前。
    Link(&'a [u8]),
}

impl<S: Store> Files<S> {
    /// `what` を、根からの名前 `path` に、`owner` の持ち物として置く。途中に無いディレクトリも作る。
    ///
    /// # 契約
    /// - 拒む: もう在れば (ディレクトリの上のディレクトリを除く) その理由
    /// - 後: `path` は `what` のもの。ファイルとディレクトリは誰でも読めて実行できる @test(sake-linux disk::tests::the_host_puts_folders_programs_and_links)
    /// - 失敗: 変えうる self — 途中のディレクトリを作った後で断る
    pub fn host_put(&mut self, path: &[u8], owner: Identity, what: Hosted<'_>) -> Answer<()> {
        match what {
            Hosted::Folder => {
                let made = self.furnish(path, owner, PLACED_MODE);
                // (在るディレクトリは、そのまま使う)
                let there = self.stat(Path::here(path), false).is_ok_and(|shown| shown.kind == Kind::Directory);
                if there { Ok(()) } else { made }
            }
            Hosted::Program(contents) => self.supply(path, owner, PLACED_MODE, contents),
            Hosted::Link(to) => self.supply_link(path, owner, to),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::store::InMemory;
    use crate::{Process, Rules, Start, Time};

    pub(crate) const OWNER: Identity = Identity { user: 7, group: 8 };

    pub(crate) fn files() -> Files<InMemory> {
        let start = Start { process: Process(2), identity: OWNER, root: OWNER, mode: 0o755, mask: 0o022, descriptors: 8, now: Time { seconds: 0, nanos: 0 } };
        Files::new(Rules::LINUX, start, InMemory::new(1 << 20))
    }

    proptest! {
        /// 置いた物は持ち主のもので、途中のディレクトリもできる。ディレクトリは何度でも置けて、ファイルは置き直さない。
        #[test]
        fn what_is_placed_belongs_to_its_owner(names in prop::collection::vec("[a-z]{1,8}", 1..4), contents in prop::collection::vec(any::<u8>(), 0..64)) {
            let mut files = files();
            let path = format!("/{}", names.join("/"));
            let file = format!("{path}/f.data");
            for _ in 0..2 {
                prop_assert!(files.host_put(path.as_bytes(), OWNER, Hosted::Folder).is_ok());
            }
            prop_assert!(files.host_put(file.as_bytes(), OWNER, Hosted::Program(&contents)).is_ok());
            prop_assert!(files.host_put(file.as_bytes(), OWNER, Hosted::Program(b"again")).is_err());
            prop_assert!(files.host_put(file.as_bytes(), OWNER, Hosted::Folder).is_err());
            let shown = files.stat(Path::here(file.as_bytes()), false).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
            prop_assert_eq!((shown.owner, usize::try_from(shown.size).ok()), (OWNER, Some(contents.len())));
        }
    }
}
