//! 実ホスト (`host::native::NativeHost`) の開き方を、ファイルの有無と作り方の表の模型と比べる。
//! 名前は ASCII の大文字と小文字を区別せずに探し、無いディレクトリの下は PathNotFound、
//! ディレクトリは IsDirectory、作らない指定で無ければ NotFound、新しく作る指定で既にあれば
//! AlreadyExists。開けばホストに置かれ、切り詰めれば長さは 0。識別は開くたびに違う。

#[cfg(test)]
mod native_host {
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use proptest::prelude::*;
    use sake::host::native::{NativeHost, millis};
    use sake::host::{Clock, Control, Create, HostPath, OpenHow, Storage, StorageError};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    /// 試験ごとの空のディレクトリ。中に `Data.TXT` (4 バイト) と `sub/` を置く。
    fn fresh() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sake-native-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("Data.TXT"), b"abcd").unwrap();
        dir
    }

    #[derive(Clone, Copy, Debug)]
    enum Target {
        /// 置いてあるファイルを、大文字と小文字を変えた名前で。
        Existing,
        /// 無いファイル。
        Missing,
        /// ディレクトリ。
        Directory,
        /// 無いディレクトリの下。
        UnderMissing,
    }

    fn create() -> impl Strategy<Value = Create> {
        prop_oneof![Just(Create::Never), Just(Create::IfMissing), Just(Create::New)]
    }

    fn target() -> impl Strategy<Value = Target> {
        prop_oneof![Just(Target::Existing), Just(Target::Missing), Just(Target::Directory), Just(Target::UnderMissing)]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]
        #[test]
        fn opening_follows_the_create_rules(target in target(), create in create(), truncate in any::<bool>(), read in any::<bool>(), write in any::<bool>()) {
            let dir = fresh();
            let mut host = NativeHost::new(dir.clone());
            let parts: Vec<String> = match target {
                Target::Existing => vec!["dATA.txt".to_owned()],
                Target::Missing => vec!["new.bin".to_owned()],
                Target::Directory => vec!["SUB".to_owned()],
                Target::UnderMissing => vec!["none".to_owned(), "x.bin".to_owned()],
            };
            let got = host.open(&HostPath::new(parts), OpenHow { read, write, create, truncate });
            let expected = match (target, create) {
                (Target::UnderMissing, _) => Err(StorageError::PathNotFound),
                (Target::Directory, _) => Err(StorageError::IsDirectory),
                (Target::Missing, Create::Never) => Err(StorageError::NotFound),
                (Target::Existing, Create::New) => Err(StorageError::AlreadyExists),
                (Target::Missing, Create::IfMissing | Create::New) => Ok((false, 0)),
                (Target::Existing, Create::Never | Create::IfMissing) => Ok((true, if truncate { 0 } else { 4 })),
            };
            prop_assert_eq!(got.map(|opened| (opened.existed, opened.len)), expected);
            let names: BTreeSet<String> = std::fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
            // 置いてあった名前は、大文字と小文字を変えて開いても、その名前のまま。
            prop_assert!(names.contains("Data.TXT"));
            prop_assert_eq!(names.contains("new.bin"), matches!(expected, Ok((false, _))));
            prop_assert_eq!(std::fs::read(dir.join("Data.TXT")).unwrap().len(), if matches!((target, expected), (Target::Existing, Ok((_, 0)))) { 0 } else { 4 });
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn each_open_gets_its_own_token_and_each_run_its_own_identity() {
        let dir = fresh();
        let mut host = NativeHost::new(dir.clone());
        let how = OpenHow { read: true, write: false, create: Create::Never, truncate: false };
        let tokens: BTreeSet<u64> = (0..5).map(|_| host.open(&HostPath::new(vec!["data.txt".to_owned()]), how).unwrap().file.0).collect();
        assert_eq!(tokens.len(), 5);
        assert_eq!(host.next_ready(), None, "要求が無ければ終端も無い");
        assert_eq!(host.poll(kome::Instant::ZERO), None);
        let runs: BTreeSet<u64> = (0..5).map(|_| host.begin().get()).collect();
        assert_eq!(runs.len(), 5);
        assert!(!host.halted());
        let before = host.now();
        host.sleep_until(kome::Instant::from_nanos(before.nanos().saturating_add(1_000_000)));
        assert!(host.now().nanos() >= before.nanos().saturating_add(1_000_000), "眠った分だけ時刻が進む");
        assert_eq!(millis(3).nanos(), 3_000_000);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
