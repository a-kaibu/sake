//! 消した名前の時刻 (`sake_winfiles::stamps::Stamps`)。操作の並びの全体は files.rs の模型と比べる。

#[cfg(test)]
mod stamps {
    use proptest::prelude::*;
    use sake_host::{FoldedPath, HostPath};
    use sake_winfiles::stamps::{Entry, Stamps};

    /// 空いた名前が前のファイルの作った時刻を渡す長さ (15 秒、100 ナノ秒の単位)。
    const TUNNEL: u64 = 150_000_000;

    fn file() -> FoldedPath {
        HostPath::new(["d", "a"].map(sake_text::Wtf8::from).to_vec()).folded()
    }

    proptest! {
        /// 消した名前は覚えていない。15 秒までに同じ名前で作ったファイルは前の作った時刻を継ぎ、番号は新しい。ディレクトリを消した後は継がない。
        #[test]
        fn a_forgotten_name_leaves_only_its_birth(born in 1u64..1 << 40, lived in 0u64..1 << 40, away in prop_oneof![0u64..1000, TUNNEL - 2..TUNNEL + 3], directory in any::<bool>()) {
            let mut stamps = Stamps::default();
            let path = file();
            let first = stamps.of(&path, born);
            let gone = born.saturating_add(lived);
            stamps.forget(&path, if directory { Entry::Directory } else { Entry::File }, gone);
            prop_assert_eq!(stamps.known(&path), None);
            let again = gone.saturating_add(away);
            let second = stamps.born(path.clone(), Entry::File, again);
            prop_assert_eq!(second.created, if !directory && away <= TUNNEL { born } else { again });
            prop_assert_eq!((second.accessed, second.written), (again, again));
            prop_assert_ne!(first, second);
            prop_assert_eq!(stamps.known(&path), Some(second));
        }
    }
}
