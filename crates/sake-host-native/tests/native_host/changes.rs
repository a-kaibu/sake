//! ディレクトリとファイルの変え方が、偽のホストと同じ。


use proptest::prelude::*;
use super::opening::fresh;
use sake_host_native::NativeHost;
use sake_host_fake::{Behavior, FakeHost};
use sake::host::{Change, Create, HostPath, OpenHow, Namespace, Relocate, StorageError};
use sake::text::Wtf8;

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
