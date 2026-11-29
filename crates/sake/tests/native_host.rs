//! 実ホスト (`host::native::NativeHost`) の開き方を、ファイルの有無と作り方の表の模型と比べる。
//! 名前は ASCII の大文字と小文字を区別せずに探し、無いディレクトリの下は PathNotFound、
//! ディレクトリは IsDirectory、作らない指定で無ければ NotFound、新しく作る指定で既にあれば
//! AlreadyExists。開けばホストに置かれ、切り詰めれば長さは 0。識別は開くたびに違う。
//! ディレクトリを作る・消す、ファイルを作る・消すの任意の並びで、実ホストと偽のホストの答えが同じ。

#[path = "common/storage.rs"]
mod storage;

#[cfg(test)]
mod native_host {
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use proptest::prelude::*;
    use super::storage::creates;
    use sake::host::native::{NativeHost, millis};
    use sake::host::fake::{Behavior, FakeHost};
    use sake::host::{Change, Clock, Control, Create, HostPath, OpenHow, Storage, StorageError};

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

    fn target() -> impl Strategy<Value = Target> {
        prop_oneof![Just(Target::Existing), Just(Target::Missing), Just(Target::Directory), Just(Target::UnderMissing)]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]
        #[test]
        fn opening_follows_the_create_rules(target in target(), create in creates(), truncate in any::<bool>(), read in any::<bool>(), write in any::<bool>()) {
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
    /// 変更の試験で使う名前 (大文字と小文字だけ違う名前、入れ子、ファイルの下、無いディレクトリの下を含む)。
    const NAMES: [&str; 9] = ["a", "A", "a/b", "A/b/c", "Data.TXT", "data.txt/x", "sub", "sub/f", "none/x"];

    #[derive(Clone, Copy, Debug)]
    enum Step {
        Change(usize, Change),
        Create(usize),
    }

    fn step() -> impl Strategy<Value = Step> {
        let change = prop_oneof![Just(Change::CreateDirectory), Just(Change::RemoveDirectory), Just(Change::RemoveFile)];
        prop_oneof![3 => (0..NAMES.len(), change).prop_map(|(at, change)| Step::Change(at, change)), 1 => (0..NAMES.len()).prop_map(Step::Create)]
    }

    fn named(at: usize) -> HostPath {
        HostPath::new(NAMES.get(at).unwrap().split('/').map(str::to_owned).collect())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(48))]
        /// ディレクトリを作る・消す、ファイルを作る・消すの任意の並びで、実ホストと偽のホストの答えが同じ。
        /// 名前の無い道筋はどちらも AccessDenied。
        #[test]
        fn directory_changes_agree_between_the_native_and_fake_hosts(steps in prop::collection::vec(step(), 0..24)) {
            let dir = fresh();
            let mut native = NativeHost::new(dir.clone());
            let mut fake = FakeHost::new(Behavior::default());
            fake.add_file("Data.TXT", b"abcd");
            prop_assert_eq!(fake.change(&HostPath::new(vec!["sub".to_owned()]), Change::CreateDirectory), Ok(()));
            let how = OpenHow { read: true, write: true, create: Create::IfMissing, truncate: false };
            for step in steps {
                match step {
                    Step::Change(at, change) => prop_assert_eq!(native.change(&named(at), change), fake.change(&named(at), change), "{:?}", step),
                    Step::Create(at) => {
                        let (got, want) = (native.open(&named(at), how), fake.open(&named(at), how));
                        prop_assert_eq!(got.map(|opened| opened.existed), want.map(|opened| opened.existed), "{:?}", step);
                        if let (Ok(got), Ok(want)) = (got, want) {
                            native.close(got.file);
                            fake.close(want.file);
                        }
                    }
                }
            }
            for change in [Change::CreateDirectory, Change::RemoveDirectory, Change::RemoveFile] {
                prop_assert_eq!(native.change(&HostPath::new(Vec::new()), change), Err(StorageError::AccessDenied));
                prop_assert_eq!(fake.change(&HostPath::new(Vec::new()), change), Err(StorageError::AccessDenied));
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
