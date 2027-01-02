//! 記述子なしの中身の見え方と、変化の知らせ。

use super::*;

/// 内容への操作。
#[derive(Clone, Copy, Debug)]
pub(super) enum Change {
    Write(u64, u64),
    Resize(u64),
    Reserve(u64, u64, bool),
    Punch(u64, u64),
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 塊ごとの状態 (無い・取っておいた・置いてある) を並べた模型と比べる。
    #[test]
    fn reserved_and_punched_contents_match_a_model(changes in proptest::collection::vec(change(), 0..24)) {
        let mut store = InMemory::new(1 << 20);
        store.create(ContentId::new(1)).unwrap();
        let (mut bytes, mut pages, mut size) = (vec![0_u8; 0x8000], [None::<bool>; 8], 0_usize);
        let page = |at: u64| usize::try_from(at / 4096).unwrap();
        for change in changes {
            match change {
                Change::Write(at, length) => {
                    store.write(ContentId::new(1), at, &vec![7; usize::try_from(length).unwrap()]).unwrap();
                    let (at, end) = (usize::try_from(at).unwrap(), usize::try_from(at.saturating_add(length)).unwrap());
                    if end > at {
                        bytes[at..end].fill(7);
                        pages[at / 4096..end.div_ceil(4096)].fill(Some(true));
                        size = size.max(end);
                    }
                }
                Change::Resize(to) => {
                    store.resize(ContentId::new(1), to).unwrap();
                    let to = usize::try_from(to).unwrap();
                    if to <= size {
                        bytes[to..].fill(0);
                        pages[to.div_ceil(4096)..].fill(None);
                    }
                    size = to;
                }
                Change::Reserve(at, end, grow) => {
                    store.reserve(ContentId::new(1), at..end, grow).unwrap();
                    if end > at {
                        for held in &mut pages[page(at)..=page(end.saturating_sub(1))] {
                            *held = Some(held.is_some());
                        }
                        if grow {
                            size = size.max(usize::try_from(end).unwrap());
                        }
                    }
                }
                Change::Punch(at, end) => {
                    store.punch(ContentId::new(1), at..end).unwrap();
                    if end > at {
                        bytes[usize::try_from(at).unwrap()..usize::try_from(end).unwrap()].fill(0);
                        for held in pages.iter_mut().take(page(end)).skip(page(at.saturating_add(4095))) {
                            *held = None;
                        }
                    }
                }
            }
            let mut out = vec![9; 0x8000];
            prop_assert_eq!(store.read(ContentId::new(1), 0, &mut out), Ok(size));
            prop_assert_eq!(&out[..size], &bytes[..size]);
            prop_assert_eq!(store.size(ContentId::new(1)), Ok(u64::try_from(size).unwrap()));
            let held = u64::try_from(pages.iter().flatten().count()).unwrap().saturating_mul(4096);
            prop_assert_eq!(store.held(ContentId::new(1)), Ok(held));
            let first = |data: bool| (0..size.div_ceil(4096)).find(|index| (pages[*index] == Some(true)) == data).map(|index| u64::try_from(index).unwrap().saturating_mul(4096));
            prop_assert_eq!(store.next(ContentId::new(1), 0, Side::Data), Ok(first(true)));
            prop_assert_eq!(store.next(ContentId::new(1), 0, Side::Gap), Ok(first(false)));
        }
    }
}

pub(super) fn change() -> impl Strategy<Value = Change> {
    let at = || prop_oneof![0..0x7000_u64, (0..7_u64).prop_map(|page| page.saturating_mul(4096))];
    let range = move || (at(), at()).prop_map(|(a, b)| (a.min(b), a.max(b)));
    prop_oneof![
        (at(), 0..0x1000_u64).prop_map(|(at, length)| Change::Write(at, length)),
        at().prop_map(Change::Resize),
        (range(), any::<bool>()).prop_map(|((at, end), grow)| Change::Reserve(at, end, grow)),
        range().prop_map(|(at, end)| Change::Punch(at, end)),
    ]
}

/// 内容は、書くだけの記述子からも、閉じた後も、名前だけで見える。無くなれば空。
#[test]
pub(super) fn a_file_shows_its_contents_without_a_descriptor() {
    let mut files = system(room());
    let fd = open(&mut files, "a", 0x201, 0o644).unwrap();
    files.write(fd, b"hello").unwrap();
    let file = files.file(fd).unwrap().unwrap();
    files.close(fd).unwrap();
    let mut out = [9; 4];
    assert_eq!((files.length(file), files.contents(file, 2, &mut out)), (Ok(5), Ok(3)));
    assert_eq!(&out, b"llo\x09");
    assert_eq!(files.contents(file, 5, &mut out), Ok(0));
    files.unlink(Path::here(b"a")).unwrap();
    assert_eq!((files.length(file), files.contents(file, 0, &mut out)), (Ok(0), Ok(0)));
    // 普通のファイルでないもの
    files.make_directory(Path::here(b"b"), 0o755).unwrap();
    let directory = open(&mut files, "b", 0, 0).unwrap();
    let (read, _) = files.pipe().unwrap();
    assert_eq!((files.file(directory), files.file(read), files.file(40)), (Ok(None), Ok(None), Err(Refusal::BadDescriptor.into())));
    files.attach(50, 7, Access::Read).unwrap();
    assert_eq!(files.file(50), Err(Failure::Unmeasured(Case::Outside)));
}

/// `contents` を書いたファイル `a` と、その記述子と見張り。
pub(super) fn watching(contents: &[u8]) -> (Files<InMemory>, i32, Watched) {
    let mut files = system(room());
    let fd = open(&mut files, "a", 0x202, 0o644).unwrap();
    files.write(fd, contents).unwrap();
    let file = files.file(fd).unwrap().unwrap();
    let watched = files.watch(file).unwrap();
    (files, fd, watched)
}

/// 見張る者の写しは、知らされた所だけを読み直せば、どの操作の後もファイルと同じ。名前と記述子が無くなっても内容は残る。
#[test]
pub(super) fn changes_reach_the_watcher() {
    let (mut files, fd, watched) = watching(b"hello");
    let file = watched.file();
    assert_eq!(files.file(fd), Ok(Some(file)));
    let before = files.clone();
    assert_eq!(files.watch(file), Err(Failure::Broken("見張れないファイル")));
    assert_eq!((&files, files.audit()), (&before, Ok(())));
    assert_eq!(files.changes(&watched), None);
    // 上から書く、二か所に書く、隙間を空けて伸ばす、縮める、長さだけ伸ばす
    files.write_at(fd, b"EL", 1).unwrap();
    assert_eq!((files.changes(&watched), files.changes(&watched)), (Some(1..3), None));
    files.write_at(fd, b"o", 4).unwrap();
    files.write_at(fd, b"h", 0).unwrap();
    files.write_at(fd, b"", 100).unwrap();
    assert_eq!(files.changes(&watched), Some(0..5));
    files.resize_open(fd, 5).unwrap();
    assert_eq!(files.changes(&watched), None);
    files.write_at(fd, b"!", 9).unwrap();
    assert_eq!(files.changes(&watched), Some(5..10));
    files.resize_open(fd, 3).unwrap();
    assert_eq!(files.changes(&watched), Some(3..10));
    files.resize(Path::here(b"a"), 6).unwrap();
    assert_eq!(files.changes(&watched), Some(3..6));
    // 自分の書き戻したものは知らされない
    files.put_back(&watched, 4, b"xy\0").unwrap();
    assert_eq!(files.put_back(&watched, 7, b"no"), Err(Failure::Broken("ファイルの終わりより先の頁を戻す")));
    let mut out = [9; 8];
    assert_eq!((files.contents(file, 0, &mut out), &out), (Ok(6), b"hEL\0xy\x09\x09"));
    assert_eq!(files.changes(&watched), None);
    // 開いて捨てるのも、名前と記述子が無くなった後の内容も同じ
    files.close(fd).unwrap();
    let fd = open(&mut files, "a", 0x401, 0).unwrap();
    assert_eq!(files.changes(&watched), Some(0..6));
    files.write(fd, b"last").unwrap();
    files.close(fd).unwrap();
    files.unlink(Path::here(b"a")).unwrap();
    assert_eq!((files.length(file), files.changes(&watched), files.audit()), (Ok(4), Some(0..4), Ok(())));
    files.unwatch(watched).unwrap();
    assert_eq!((files.length(file), files.audit()), (Ok(0), Ok(())));
    assert_eq!(files.watch(file), Err(Failure::Broken("見張れないファイル")));
}

/// 写しがファイルの終わりより先に書いたものは、ファイルには無いが写しには見え、書き込みが伸ばせば内容になり、長さを変えれば消える。
#[test]
pub(super) fn what_is_past_the_end_stays_in_the_page() {
    let (mut files, fd, watched) = watching(b"ab");
    let file = watched.file();
    // 写しに見えるもの、ファイルの内容、変わった所
    let seen = |files: &mut Files<InMemory>, from: u64| {
        let (mut shown, mut read) = ([0; 9], [0; 9]);
        let shown = files.contents(file, from, &mut shown).map(|count| shown[..count].to_vec()).unwrap();
        let read = files.read_at(fd, &mut read, 0).map(|count| read[..count].to_vec()).unwrap();
        (String::from_utf8(shown).unwrap(), String::from_utf8(read).unwrap(), files.changes(&watched))
    };
    let is = |shown: &str, read: &str, changes| (shown.to_owned(), read.to_owned(), changes);
    assert_eq!(files.put_back(&watched, 0, b"ABcdefg"), Ok(()));
    assert_eq!(seen(&mut files, 0), is("ABcdefg", "AB", None));
    assert_eq!((seen(&mut files, 4), seen(&mut files, 7), seen(&mut files, 9)), (is("efg", "AB", None), is("", "AB", None), is("", "AB", None)));
    // 伸びない書き込みは尾に触れない。二つ先への書き込みは、間の尾を内容にし、残りは尾のまま
    for (data, at, shown, read, changed) in [("b", 1, "Abcdefg", "Ab", 1..2), ("E", 4, "AbcdEfg", "AbcdE", 2..5), ("F", 5, "AbcdEFg", "AbcdEF", 5..6), ("!", 8, "AbcdEFg\0!", "AbcdEFg\0!", 6..9)] {
        files.write_at(fd, data.as_bytes(), at).unwrap();
        assert_eq!(seen(&mut files, 0), is(shown, read, Some(changed)));
    }
    // 長さを変えれば消える。同じ長さなら残る。0 に書き直しても消える
    files.resize_open(fd, 2).unwrap();
    files.put_back(&watched, 0, b"ABcd").unwrap();
    files.changes(&watched).unwrap();
    files.resize_open(fd, 2).unwrap();
    assert_eq!(seen(&mut files, 0), is("ABcd", "AB", None));
    files.resize_open(fd, 1).unwrap();
    assert_eq!(seen(&mut files, 0), is("A", "A", Some(1..4)));
    files.put_back(&watched, 0, b"Ab").unwrap();
    files.resize_open(fd, 3).unwrap();
    assert_eq!(seen(&mut files, 0), is("A\0\0", "A\0\0", Some(1..3)));
    files.put_back(&watched, 0, b"123x").unwrap();
    files.put_back(&watched, 0, b"123\0").unwrap();
    assert_eq!(seen(&mut files, 0), is("123", "123", None));
    // 見張り終えても、ファイルが在る間は残る
    files.put_back(&watched, 0, b"123x").unwrap();
    files.unwatch(watched).unwrap();
    let mut out = [0; 9];
    assert_eq!((files.contents(file, 0, &mut out), &out[..4]), (Ok(4), &b"123x"[..]));
}

/// 名前も使うものも無くなった内容は残らない。
#[test]
pub(super) fn nothing_is_left_behind() {
    let mut files = system(room());
    for round in 0..100 {
        let fd = open(&mut files, "a", 0x202, 0o644).unwrap();
        files.write(fd, &vec![1; 200_000]).unwrap_or_else(|failure| panic!("{round}: {failure:?}"));
        files.unlink(Path::here(b"a")).unwrap();
        files.close(fd).unwrap();
    }
    files.audit().unwrap();
}
