//! 中身・ディレクトリ・穴の扱い。

use super::*;

#[test]
pub(super) fn a_directory_is_entered_through_its_descriptor() {
    let mut files = system(room());
    files.make_directory(Path::here(b"a"), 0o755).unwrap();
    let fd = open(&mut files, "a", 0x10_0000, 0).unwrap();
    files.enter_open(fd).unwrap();
    files.make_directory(Path::here(b"b"), 0o755).unwrap();
    assert!(files.stat(Path::here(b"/a/b"), false).is_ok());
    // 開いてあるディレクトリからの名前。`/` で始まれば根から
    assert!(files.stat(Path { from: From::Open(fd), name: b"b" }, false).is_ok());
    assert!(files.stat(Path { from: From::Open(60), name: b"/a" }, false).is_ok());
    assert_eq!(files.stat(Path { from: From::Open(60), name: b"a" }, false), Err(Refusal::BadDescriptor.into()));
    files.audit().unwrap();
}

#[test]
pub(super) fn contents_are_kept_as_written() {
    let mut store = InMemory::new(8192);
    store.create(1).unwrap();
    store.write(1, 2, b"abc").unwrap();
    let mut out = [9; 8];
    assert_eq!(store.read(1, 1, &mut out), Ok(4));
    assert_eq!(&out, b"\0abc\x09\x09\x09\x09");
    assert_eq!(store.read(1, 5, &mut out), Ok(0));
    store.resize(1, 3).unwrap();
    store.resize(1, 4).unwrap();
    assert_eq!((store.read(1, 0, &mut out), &out[..4], store.size(1)), (Ok(4), b"\0\0a\0".as_slice(), Ok(4)));
    store.create(2).unwrap();
    assert_eq!(store.write(2, 4095, b"12"), Err(StoreError::Full));
    assert_eq!(store.size(2), Ok(0));
    store.write(2, 4094, b"12").unwrap();
    assert_eq!(store.count(), 2);
    store.remove(1).unwrap();
    assert_eq!((store.count(), store.size(1), store.remove(1)), (1, Err(StoreError::Failed), Err(StoreError::Failed)));
    store.write(2, 4096, b"7890").unwrap();
    let mut out = [9; 5];
    assert_eq!((store.read(2, 4095, &mut out), &out), (Ok(5), b"27890"));
}

/// 書いたことの無い所は場所を取らず、置いてある所と隙間の境目を探せる。
#[test]
pub(super) fn gaps_take_no_room() {
    let mut store = InMemory::new(8192);
    store.create(1).unwrap();
    store.write(1, 1 << 40, b"abc").unwrap();
    store.write(1, 10, b"d").unwrap();
    assert_eq!((store.held(1), store.size(1)), (Ok(8192), Ok((1 << 40) + 3)));
    let find = |at, side| store.next(1, at, side).unwrap();
    assert_eq!([0, 4095, 4096, 1 << 40, (1 << 40) + 3].map(|at| find(at, Side::Data)), [Some(0), Some(4095), Some(1 << 40), Some(1 << 40), None]);
    assert_eq!([0, 4095, 4096, 5000, 1 << 40].map(|at| find(at, Side::Gap)), [Some(4096), Some(4096), Some(4096), Some(5000), None]);
    store.resize(1, 11).unwrap();
    store.resize(1, 10).unwrap();
    store.resize(1, 20).unwrap();
    let mut out = [9; 12];
    assert_eq!((store.read(1, 8, &mut out), out, store.held(1)), (Ok(12), [0; 12], Ok(4096)));
    store.resize(1, 0).unwrap();
    assert_eq!(store.held(1), Ok(0));
}
