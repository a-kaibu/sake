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
