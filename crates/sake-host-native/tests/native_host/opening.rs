//! ファイルの開き方と名前の照合。

use sake_ordered::BTreeSet;

use proptest::prelude::*;
use sake_harness::Scratch;
use super::storage::creates;
use sake_host_native::{NativeHost, millis};
use sake_host_fake::{Behavior, FakeHost};
use sake::host::{Change, Clock, Control, Create, HostPath, OpenHow, Ready, Namespace, Transfers, StorageError};
use sake::text::Wtf8;

/// 試験ごとの空のディレクトリ (落とすと消える)。中に `Data.TXT` (4 バイト) と `sub/` を置く。
pub(super) fn fresh() -> Scratch {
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
