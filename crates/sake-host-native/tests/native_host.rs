//! 実ホスト (`host::native::NativeHost`) の開き方を、ファイルの有無と作り方の表の模型と比べる。
//! 名前は ASCII の大文字と小文字を区別せずに探し、無いディレクトリの下は PathNotFound、
//! ディレクトリは IsDirectory、作らない指定で無ければ NotFound、新しく作る指定で既にあれば
//! AlreadyExists。開けばホストに置かれ、切り詰めれば長さは 0。識別は開くたびに違う。
//! ディレクトリを作る・消す、ファイルを作る・消すの任意の並びで、実ホストと偽のホストの答えが同じ。

#[path = "../../sake/tests/common/storage.rs"]
mod storage;

#[cfg(test)]
mod native_host {
    use sake_ordered::BTreeSet;

    use proptest::prelude::*;
    use sake_harness::Scratch;
    use super::storage::creates;
    use sake_host_native::{NativeHost, millis};
    use sake_host_fake::{Behavior, FakeHost};
    use sake::host::{Change, Clock, Control, Create, HostPath, OpenHow, Ready, Namespace, Relocate, Resume, Transfers, StorageError};
    use sake::text::Wtf8;

    /// 試験ごとの空のディレクトリ (落とすと消える)。中に `Data.TXT` (4 バイト) と `sub/` を置く。
    fn fresh() -> Scratch {
        let dir = Scratch::new("native-host").unwrap();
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
            let mut host = NativeHost::new(dir.path().to_path_buf());
            let parts: Vec<Wtf8> = match target {
                Target::Existing => vec![Wtf8::from("dATA.txt")],
                Target::Missing => vec![Wtf8::from("new.bin")],
                Target::Directory => vec![Wtf8::from("SUB")],
                Target::UnderMissing => vec![Wtf8::from("none"), Wtf8::from("x.bin")],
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
            let names: BTreeSet<String> = std::fs::read_dir(dir.path()).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
            // 置いてあった名前は、大文字と小文字を変えて開いても、その名前のまま。
            prop_assert!(names.contains("Data.TXT"));
            prop_assert_eq!(names.contains("new.bin"), matches!(expected, Ok((false, _))));
            prop_assert_eq!(std::fs::read(dir.join("Data.TXT")).unwrap().len(), if matches!((target, expected), (Target::Existing, Ok((_, 0)))) { 0 } else { 4 });
        }
    }

    #[test]
    fn each_open_gets_its_own_token_and_each_run_its_own_identity() {
        let dir = fresh();
        let mut host = NativeHost::new(dir.path().to_path_buf());
        let how = OpenHow { read: true, write: false, create: Create::Never, truncate: false };
        let tokens: BTreeSet<u64> = (0..5).map(|_| host.open(&HostPath::new(vec![Wtf8::from("data.txt")]), how).unwrap().file.0).collect();
        assert_eq!(tokens.len(), 5);
        assert_eq!(host.next_ready(), Ready::Idle, "要求が無ければ終端も無い");
        assert_eq!(host.poll(kome::Instant::ZERO), None);
        let runs: BTreeSet<u64> = (0..5).map(|_| host.begin().get()).collect();
        assert_eq!(runs.len(), 5);
        assert!(!host.halted());
        let before = host.now();
        host.sleep_until(kome::Instant::from_nanos(before.nanos().saturating_add(1_000_000)));
        assert!(host.now().nanos() >= before.nanos().saturating_add(1_000_000), "眠った分だけ時刻が進む");
        assert_eq!(millis(3).nanos(), 3_000_000);
    }
    /// `names` のどれも、中身のある既存のファイルとして開ける。
    fn opens_existing(host: &mut NativeHost, names: &[&str]) {
        let how = OpenHow { read: true, write: false, create: Create::Never, truncate: false };
        for name in names {
            let opened = host.open(&HostPath::new(vec![Wtf8::from(*name)]), how);
            assert!(matches!(opened, Ok(opened) if opened.existed && opened.len > 0), "{name}: {opened:?}");
        }
    }

    /// 空の根は現在のディレクトリ (cargo の試験はクレートのディレクトリで走るので Cargo.toml を開ける)。名前だけの
    /// 実行ファイルの `Path::parent` は空の道筋で、前の sake は起動で記憶域を読めずに止まった。大文字と小文字の
    /// 違う名前はディレクトリを読んで探すので、空の道筋のままでは読めずに失敗する。
    #[test]
    fn an_empty_root_is_the_current_directory() {
        let mut host = NativeHost::new(std::path::PathBuf::new());
        opens_existing(&mut host, &["Cargo.toml", "CARGO.toml"]);
    }

    /// 名前の大文字と小文字は Windows 実機の大文字の表 (LCMAP_UPPERCASE と同じ) で畳んで照合する: ASCII の外
    /// (全角の英字、アクセントのある文字) も畳み (ASCII だけを畳むと、ゲストが小文字で書いた日本語版の名前を
    /// 開けない)、Unicode の畳み方では同じになる Kelvin 記号 (U+212A) と k、ẞ と ß は別の名前 (guest/namecase.golden)。
    #[test]
    fn names_are_matched_with_the_measured_upper_table() {
        let dir = Scratch::new("native-fold").unwrap();
        dir.write(&[("ＤＡＴＡ.txt", b"wide".as_slice()), ("É.txt", b"accent".as_slice()), ("k.txt", b"k".as_slice()), ("ß.txt", b"sharp".as_slice())]).unwrap();
        let mut host = NativeHost::new(dir.path().to_path_buf());
        opens_existing(&mut host, &["ｄａｔａ.TXT", "é.txt", "K.txt"]);
        let how = OpenHow { read: true, write: false, create: Create::Never, truncate: false };
        for name in ["\u{212A}.txt", "\u{1E9E}.txt"] {
            let opened = host.open(&HostPath::new(vec![Wtf8::from(name)]), how);
            assert!(opened.is_err(), "{name} は別の名前: {opened:?}");
        }
    }

    /// 要求が無ければ、終端を待つ口は限りまで眠る (要求は受けた時点で終端するので、他に待つものは無い)。
    #[test]
    fn a_native_wait_without_requests_sleeps_until_the_limit() {
        let dir = fresh();
        let mut host = NativeHost::new(dir.path().to_path_buf());
        let before = host.now();
        host.await_ready(Some(kome::Instant::from_nanos(before.nanos().saturating_add(2_000_000))));
        assert!(host.now().nanos() >= before.nanos().saturating_add(2_000_000), "限りまで眠る");
        assert_eq!(host.next_ready(), Ready::Idle);
    }

    /// 変更の試験で使う名前 (大文字と小文字だけ違う名前、入れ子、ファイルの下、無いディレクトリの下を含む)。
    const NAMES: [&str; 9] = ["a", "A", "a/b", "A/b/c", "Data.TXT", "data.txt/x", "sub", "sub/f", "none/x"];

    #[derive(Clone, Copy, Debug)]
    enum Step {
        Change(usize, Change),
        Create(usize),
    }

    fn step() -> impl Strategy<Value = Step> {
        let change = prop_oneof![Just(Change::CreateDirectory), Just(Change::CreateTree), Just(Change::RemoveDirectory), Just(Change::RemoveFile)];
        prop_oneof![3 => (0..NAMES.len(), change).prop_map(|(at, change)| Step::Change(at, change)), 1 => (0..NAMES.len()).prop_map(Step::Create)]
    }

    #[derive(Clone, Copy, Debug)]
    enum Relocation {
        Step(Step),
        Relocate(usize, usize, sake::host::Relocation),
    }

    fn how() -> impl Strategy<Value = sake::host::Relocation> {
        (prop_oneof![Just(Relocate::Move), Just(Relocate::Copy), Just(Relocate::Reserve)], any::<bool>()).prop_map(|(how, replace)| sake::host::Relocation { how, replace })
    }

    fn relocation_step() -> impl Strategy<Value = Relocation> {
        let how = how();
        prop_oneof![2 => step().prop_map(Relocation::Step), 3 => (0..NAMES.len(), 0..NAMES.len(), how).prop_map(|(from, to, how)| Relocation::Relocate(from, to, how))]
    }

    #[derive(Clone, Copy, Debug)]
    enum Linking {
        Step(Step),
        Link(usize, usize),
        Relocate(usize, usize, sake::host::Relocation),
    }

    fn linking_step() -> impl Strategy<Value = Linking> {
        let how = how();
        prop_oneof![
            3 => step().prop_map(Linking::Step),
            3 => (0..NAMES.len(), 0..NAMES.len()).prop_map(|(from, to)| Linking::Link(from, to)),
            2 => (0..NAMES.len(), 0..NAMES.len(), how).prop_map(|(from, to, how)| Linking::Relocate(from, to, how)),
        ]
    }

    fn named(at: usize) -> HostPath {
        HostPath::new(NAMES.get(at).unwrap().split('/').map(Wtf8::from).collect())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(48))]
        /// ディレクトリを作る・消す、ファイルを作る・消すの任意の並びで、実ホストと偽のホストの答えが同じ。
        /// 名前の無い道筋はどちらも AccessDenied。
        #[test]
        fn directory_changes_agree_between_the_native_and_fake_hosts(steps in prop::collection::vec(step(), 0..24)) {
            let dir = fresh();
            let mut native = NativeHost::new(dir.path().to_path_buf());
            let mut fake = FakeHost::new(Behavior::default());
            fake.add_file("Data.TXT", b"abcd");
            prop_assert_eq!(fake.change(&HostPath::new(vec![Wtf8::from("sub")]), Change::CreateDirectory), Ok(()));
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
            for change in [Change::CreateDirectory, Change::CreateTree, Change::RemoveDirectory, Change::RemoveFile] {
                prop_assert_eq!(native.change(&HostPath::new(Vec::new()), change), Err(StorageError::AccessDenied));
                prop_assert_eq!(fake.change(&HostPath::new(Vec::new()), change), Err(StorageError::AccessDenied));
            }
        }

        /// 作る・消す・移す・写すの任意の並び (同じ名前、大文字と小文字だけ違う名前、ディレクトリを在る名前や自分の下へ
        /// 移す、ディレクトリへ写すを含む) で、実ホストと偽のホストの答え (失敗、長さ) と、最後に並べた中身が同じ。
        /// 名前の無い道筋はどちらも AccessDenied。
        #[test]
        fn relocations_agree_between_the_native_and_fake_hosts(steps in prop::collection::vec(relocation_step(), 0..24)) {
            let dir = fresh();
            let mut native = NativeHost::new(dir.path().to_path_buf());
            let mut fake = FakeHost::new(Behavior::default());
            fake.add_file("Data.TXT", b"abcd");
            prop_assert_eq!(fake.change(&HostPath::new(vec![Wtf8::from("sub")]), Change::CreateDirectory), Ok(()));
            let how = OpenHow { read: true, write: true, create: Create::IfMissing, truncate: false };
            for step in steps {
                match step {
                    Relocation::Step(step) => match step {
                        Step::Change(at, change) => prop_assert_eq!(native.change(&named(at), change), fake.change(&named(at), change), "{:?}", step),
                        Step::Create(at) => {
                            let (got, want) = (native.open(&named(at), how), fake.open(&named(at), how));
                            prop_assert_eq!(got.map(|opened| opened.existed), want.map(|opened| opened.existed), "{:?}", step);
                            if let (Ok(got), Ok(want)) = (got, want) {
                                native.close(got.file);
                                fake.close(want.file);
                            }
                        }
                    },
                    Relocation::Relocate(from, to, how) => {
                        prop_assert_eq!(native.relocate(&named(from), &named(to), how), fake.relocate(&named(from), &named(to), how), "{} -> {} {:?}", NAMES.get(from).unwrap(), NAMES.get(to).unwrap(), how);
                    }
                }
            }
            for kind in [Relocate::Move, Relocate::Copy, Relocate::Reserve] {
                let how = sake::host::Relocation { how: kind, replace: false };
                prop_assert_eq!(native.relocate(&HostPath::new(Vec::new()), &named(0), how), Err(StorageError::AccessDenied));
                prop_assert_eq!(fake.relocate(&HostPath::new(Vec::new()), &named(0), how), Err(StorageError::AccessDenied));
            }
            prop_assert_eq!(native.list(&HostPath::new(Vec::new())), fake.list(&HostPath::new(Vec::new())));
            for at in 0..NAMES.len() {
                prop_assert_eq!(native.list(&named(at)), fake.list(&named(at)), "{}", NAMES.get(at).unwrap());
            }
        }

        /// 作る・消す・移す・写す・リンクを足すの任意の並びで、実ホストと偽のホストの答えが同じで、最後の名前の数と
        /// 「二つの名前が同じ中身か」の関係も同じ。
        #[test]
        fn links_agree_between_the_native_and_fake_hosts(steps in prop::collection::vec(linking_step(), 0..32)) {
            let dir = fresh();
            let mut native = NativeHost::new(dir.path().to_path_buf());
            let mut fake = FakeHost::new(Behavior::default());
            fake.add_file("Data.TXT", b"abcd");
            prop_assert_eq!(fake.change(&HostPath::new(vec![Wtf8::from("sub")]), Change::CreateDirectory), Ok(()));
            let how = OpenHow { read: true, write: true, create: Create::IfMissing, truncate: false };
            for step in steps {
                match step {
                    Linking::Step(Step::Change(at, change)) => prop_assert_eq!(native.change(&named(at), change), fake.change(&named(at), change), "{:?}", step),
                    Linking::Step(Step::Create(at)) => {
                        let (got, want) = (native.open(&named(at), how), fake.open(&named(at), how));
                        prop_assert_eq!(got.map(|opened| (opened.existed, opened.len)), want.map(|opened| (opened.existed, opened.len)), "{:?}", step);
                        if let (Ok(got), Ok(want)) = (got, want) {
                            native.close(got.file);
                            fake.close(want.file);
                        }
                    }
                    Linking::Link(from, to) => prop_assert_eq!(native.link(&named(from), &named(to)), fake.link(&named(from), &named(to)), "{:?}", step),
                    Linking::Relocate(from, to, how) => prop_assert_eq!(native.relocate(&named(from), &named(to), how), fake.relocate(&named(from), &named(to), how), "{:?}", step),
                }
            }
            prop_assert_eq!(native.link(&HostPath::new(Vec::new()), &named(0)), Err(StorageError::AccessDenied));
            prop_assert_eq!(fake.link(&HostPath::new(Vec::new()), &named(0)), Err(StorageError::AccessDenied));
            for left in 0..NAMES.len() {
                let (got, want) = (native.identify(&named(left)), fake.identify(&named(left)));
                prop_assert_eq!(got.map(|found| found.map(|found| found.links)), want.map(|found| found.map(|found| found.links)), "{:?}", NAMES.get(left));
                for right in 0..NAMES.len() {
                    let same = |host: &mut dyn Namespace| {
                        let node = |host: &mut dyn Namespace, at| host.identify(&named(at)).ok().flatten().map(|found| found.node);
                        let first = node(host, left);
                        first.is_some() && first == node(host, right)
                    };
                    prop_assert_eq!(same(&mut native), same(&mut fake), "{:?} {:?}", NAMES.get(left), NAMES.get(right));
                }
            }
        }

        /// 同じ変更の並びの後、どの名前と根を並べても、実ホストと偽のホストの答え (名前の綴り、種類、長さ、失敗) が同じ。
        #[test]
        fn listings_agree_between_the_native_and_fake_hosts(steps in prop::collection::vec(step(), 0..24)) {
            let dir = fresh();
            let mut native = NativeHost::new(dir.path().to_path_buf());
            let mut fake = FakeHost::new(Behavior::default());
            fake.add_file("Data.TXT", b"abcd");
            prop_assert_eq!(fake.change(&HostPath::new(vec![Wtf8::from("sub")]), Change::CreateDirectory), Ok(()));
            let how = OpenHow { read: true, write: true, create: Create::IfMissing, truncate: false };
            for step in steps {
                match step {
                    Step::Change(at, change) => {
                        prop_assert_eq!(native.change(&named(at), change), fake.change(&named(at), change));
                    }
                    Step::Create(at) => {
                        if let Ok(opened) = native.open(&named(at), how) {
                            native.close(opened.file);
                        }
                        if let Ok(opened) = fake.open(&named(at), how) {
                            fake.close(opened.file);
                        }
                    }
                }
            }
            prop_assert_eq!(native.list(&HostPath::new(Vec::new())), fake.list(&HostPath::new(Vec::new())));
            for at in 0..NAMES.len() {
                prop_assert_eq!(native.list(&named(at)), fake.list(&named(at)), "{}", NAMES.get(at).unwrap());
            }
        }
    }

    /// W 版の関数の名前の対になっていないサロゲートは、実ホストの OS の名前 (Unix は WTF-8 のバイト、Windows は
    /// UTF-16) を通っても同じ名前に戻り、大文字の表で照合し、別のサロゲートの名前とは別のファイル。偽のホストも同じ答え。
    #[test]
    fn lone_surrogate_names_survive_the_native_host() {
        let dir = fresh();
        let mut native = NativeHost::new(dir.path().to_path_buf());
        let mut fake = FakeHost::new(Behavior::default());
        let how = OpenHow { read: true, write: true, create: Create::IfMissing, truncate: false };
        let name = |units: &[u16]| HostPath::new(vec![Wtf8::from_units(units)]);
        let lone = [0x61, 0xD800, 0x2E, 0x74];
        let hosts: [&mut dyn Namespace; 2] = [&mut native, &mut fake];
        for host in hosts {
            let first = host.open(&name(&lone), how).unwrap();
            assert!(!first.existed);
            host.close(first.file);
            let upper = host.open(&name(&[0x41, 0xD800, 0x2E, 0x54]), how).unwrap();
            assert!(upper.existed, "大文字の名前は同じファイル");
            host.close(upper.file);
            let other = host.open(&name(&[0x61, 0xDC00, 0x2E, 0x74]), how).unwrap();
            assert!(!other.existed, "別のサロゲートは別の名前");
            host.close(other.file);
            assert_eq!(host.change(&HostPath::new(vec![Wtf8::from_units(&[0xDBFF])]), Change::CreateDirectory), Ok(()));
        }
        // fresh の作るファイル (Data.TXT・sub) は偽のホストに無いので、サロゲートの名前だけを比べる。
        let lone_only = |listed: Vec<sake::host::Listed>| listed.into_iter().filter(|entry| entry.name.as_str().is_none()).collect::<Vec<_>>();
        let listed = lone_only(native.list(&HostPath::new(Vec::new())).unwrap());
        assert_eq!(listed, lone_only(fake.list(&HostPath::new(Vec::new())).unwrap()));
        let units: Vec<Vec<u16>> = listed.iter().map(|entry| entry.name.to_units()).collect();
        assert_eq!(units, [vec![0x61, 0xD800, 0x2E, 0x74], vec![0x61, 0xDC00, 0x2E, 0x74], vec![0xDBFF]]);
    }

    /// 仮想の時計は命令と眠りでだけ進み (実時間で待たない)、壁時計は決まった時刻に仮想の時刻を足したもの。
    #[test]
    fn the_virtual_clock_moves_only_with_steps_and_sleeps() {
        let dir = fresh();
        let mut host = NativeHost::new(dir.path().to_path_buf()).with_virtual_clock();
        assert_eq!(host.now(), kome::Instant::ZERO);
        assert_eq!(host.wall(), sake::host::WallClock::FIXED);
        host.ran(sake::host::Work { steps: 1_500, pixels: 640 });
        assert_eq!(host.now().nanos(), 15_640);
        let started = std::time::Instant::now();
        host.sleep_until(kome::Instant::from_nanos(10_000_000_000));
        assert!(started.elapsed() < std::time::Duration::from_secs(1), "仮想の時計の眠りは実時間で待たない");
        assert_eq!(host.now().nanos(), 10_000_000_000);
        // 過去への眠りは時刻を戻さない。
        host.sleep_until(kome::Instant::from_nanos(5));
        assert_eq!(host.now().nanos(), 10_000_000_000);
        assert_eq!(host.wall().utc, sake::host::WallClock::FIXED.utc + 100_000_000);
        assert_eq!(host.wall().bias, -540);
    }

    /// 保存を開いたホストの時計は、実時間でも仮想でも保存した時刻から進み、実行の識別は保存した側より後になる。
    #[test]
    fn a_resumed_clock_goes_on_from_the_saved_time() {
        let dir = fresh();
        let (after, at) = (kome::InstanceId::new(4), kome::Instant::from_nanos(3_600_000_000_000));
        let mut real = NativeHost::new(dir.path().to_path_buf());
        assert_eq!(real.resume(after, at), kome::InstanceId::new(5));
        let now = real.now();
        assert!(now >= at && now.nanos() - at.nanos() < 600_000_000_000, "{now:?}");
        assert!(real.now() >= now);
        let mut simulated = NativeHost::new(dir.path().to_path_buf()).with_virtual_clock();
        assert_eq!(simulated.resume(after, at), kome::InstanceId::new(5));
        assert_eq!(simulated.now(), at);
    }
}
