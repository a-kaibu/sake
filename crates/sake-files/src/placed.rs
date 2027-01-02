//! ホストが渡すもの (動的リンカと共有ライブラリ、ゲストに読ませるファイル) を、木に置く。どの OS の層にも依らない。

use crate::Links;
use crate::open::stored;
use crate::store::{Borrowed, Origin, Outside, Store};
use crate::{Answer, Files, Identity, Kind, Path, Stamp, Touch};

/// 置いたファイルとディレクトリの権限: 持ち主だけが書けて、誰でも読めて実行できる。
const PLACED_MODE: u16 = 0o755;

/// ホストが渡すもの。内容を変えた時刻は、ホストのものなら [`Stamp::At`]、ホストに元が無ければ [`Stamp::Now`]。
#[derive(Clone, Copy, Debug)]
pub enum Hosted<'a> {
    /// ディレクトリ。
    Folder(Stamp),
    /// 誰でも読めて実行できるファイルと、その内容。
    Program(&'a [u8], Stamp),
    /// シンボリックリンクと、指す名前。
    Link(&'a [u8], Stamp),
}

impl<S: Store> Files<S> {
    /// `what` を、根からの名前 `path` に、`owner` の持ち物として置く。途中に無いディレクトリも作る。
    ///
    /// # 契約
    /// - 拒む: もう在れば (ディレクトリの上のディレクトリを除く) その理由
    /// - 後: `path` は `what` のもの。ファイルとディレクトリは誰でも読めて実行できる @test(sake-linux disk::tests::the_host_puts_folders_programs_and_links)
    /// - 後: 読んだ時刻と内容を変えた時刻は、[`Stamp::At`] ならその時刻。在るディレクトリも同じ @test(what_the_host_puts_keeps_its_times)
    /// - 失敗: 変えうる self — 途中のディレクトリを作った後で断る
    pub fn host_put(&mut self, path: &[u8], owner: Identity, what: Hosted<'_>) -> Answer<()> {
        let stamp = match what {
            Hosted::Folder(stamp) => {
                let made = self.furnish(path, owner, PLACED_MODE);
                // (在るディレクトリは、そのまま使う)
                let there = self.stat(Path::here(path), Links::Keep).is_ok_and(|shown| shown.kind == Kind::Directory);
                if !there {
                    made?;
                }
                stamp
            }
            Hosted::Program(contents, stamp) => {
                self.supply(path, owner, PLACED_MODE, contents)?;
                stamp
            }
            Hosted::Link(to, stamp) => {
                self.supply_link(path, owner, to)?;
                stamp
            }
        };
        let reached = self.reach(Path::here(path), Links::Keep)?;
        self.tree.set_times(reached.node, Touch { accessed: stamp, modified: stamp })
    }
}

impl<O: Origin> Files<Outside<O>> {
    /// ホストの中身 `far` を中身に持つファイルを、根からの名前 `path` に [`Files::host_put`] の
    /// ファイルと同じく置く。中身は読むときに取りに行く。
    ///
    /// # 契約
    /// - 拒む: もう在ればその理由
    /// - 後: `path` はホストの中身のファイルで、時刻は `stamp` @test(a_lent_file_reads_like_a_put_one)
    /// - 失敗: 変えうる self — 名前を作った後で断る
    pub fn host_lend(&mut self, path: &[u8], owner: Identity, far: Borrowed, stamp: Stamp) -> Answer<()> {
        let content = self.supply_empty(path, owner, PLACED_MODE)?;
        self.store.lend(content, far).map_err(stored)?;
        let reached = self.reach(Path::here(path), Links::Keep)?;
        self.tree.set_times(reached.node, Touch { accessed: stamp, modified: stamp })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::store::{InMemory, Key};
    use crate::{Process, Rules, Start, Time};

    pub(crate) const OWNER: Identity = Identity { user: 7, group: 8 };

    /// 性質の中で、断られない操作の答えを取り出す。
    pub(crate) fn succeeded<T>(answer: crate::Answer<T>) -> Result<T, TestCaseError> {
        answer.map_err(|failure| TestCaseError::fail(format!("{failure:?}")))
    }

    pub(crate) fn files() -> Files<InMemory> {
        let start = Start { process: Process(2), identity: OWNER, root: OWNER, mode: 0o755, mask: 0o022, descriptors: 8, now: Time { seconds: 0, nanos: 0 } };
        Files::new(Rules::LINUX, start, InMemory::new(1 << 20))
    }

    #[test]
    fn a_lent_file_reads_like_a_put_one() {
        let start = Start { process: Process(2), identity: OWNER, root: OWNER, mode: 0o755, mask: 0o022, descriptors: 8, now: Time { seconds: 0, nanos: 0 } };
        let mut files = Files::new(Rules::LINUX, start, Outside::new(1 << 20, vec![b"contents".to_vec()]));
        let stamp = Stamp::At(Time { seconds: 5, nanos: 6 });
        files.host_lend(b"/d/f", OWNER, Borrowed { key: Key(0), size: 8 }, stamp).unwrap();
        assert!(files.host_lend(b"/d/f", OWNER, Borrowed { key: Key(0), size: 8 }, stamp).is_err());
        let shown = files.stat(Path::here(b"/d/f"), Links::Keep).unwrap();
        assert_eq!((shown.owner, shown.size, shown.times.modified), (OWNER, 8, Time { seconds: 5, nanos: 6 }));
    }

    proptest! {
        /// 置いた物は持ち主のもので、途中のディレクトリもできる。ディレクトリは何度でも置けて、ファイルは置き直さない。
        #[test]
        fn what_is_placed_belongs_to_its_owner(names in prop::collection::vec("[a-z]{1,8}", 1..4), contents in prop::collection::vec(any::<u8>(), 0..64)) {
            let mut files = files();
            let path = format!("/{}", names.join("/"));
            let file = format!("{path}/f.data");
            for _ in 0..2 {
                prop_assert!(files.host_put(path.as_bytes(), OWNER, Hosted::Folder(Stamp::Now)).is_ok());
            }
            prop_assert!(files.host_put(file.as_bytes(), OWNER, Hosted::Program(&contents, Stamp::Now)).is_ok());
            prop_assert!(files.host_put(file.as_bytes(), OWNER, Hosted::Program(b"again", Stamp::Now)).is_err());
            prop_assert!(files.host_put(file.as_bytes(), OWNER, Hosted::Folder(Stamp::Now)).is_err());
            let shown = files.stat(Path::here(file.as_bytes()), Links::Keep).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
            prop_assert_eq!((shown.owner, usize::try_from(shown.size).ok()), (OWNER, Some(contents.len())));
        }
    }

    proptest! {
        /// ディレクトリは、中に物を置いた後にもう一度渡せば、頼んだ時刻になる。
        #[test]
        fn what_the_host_puts_keeps_its_times(seconds in -10_000_i64..10_000_000_000, nanos in 0_u32..1_000_000_000, contents in proptest::collection::vec(any::<u8>(), 0..8)) {
            let mut files = files();
            let stamp = Stamp::At(Time { seconds, nanos });
            prop_assert!(files.host_put(b"/d", OWNER, Hosted::Folder(stamp)).is_ok());
            prop_assert!(files.host_put(b"/d/f", OWNER, Hosted::Program(&contents, stamp)).is_ok());
            prop_assert!(files.host_put(b"/d/l", OWNER, Hosted::Link(b"f", stamp)).is_ok());
            prop_assert!(files.host_put(b"/d", OWNER, Hosted::Folder(stamp)).is_ok());
            for path in [&b"/d"[..], b"/d/f", b"/d/l"] {
                let times = files.stat(Path::here(path), Links::Keep).unwrap().times;
                prop_assert_eq!((times.accessed, times.modified), (Time { seconds, nanos }, Time { seconds, nanos }));
            }
        }
    }
}
