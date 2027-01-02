//! 拒まれた呼び出しは何も変えず、開いたものはプロセスで分け合う。

use sake_files::Links;
use core::ops::Range;
use super::*;

/// 乱数の操作一つ。
pub(super) fn operation() -> impl Strategy<Value = Vec<String>> {
    let path = prop::sample::select(vec!["a", "A", "b", "a/b", "a/b/c", "b/a", ".", "..", "a/..", "a/", "/", "/a", "b/."]).prop_map(str::to_owned);
    let fd = (2..8).prop_map(|fd: i32| fd.to_string());
    let one = prop::sample::select(vec!["unlink", "rmdir", "chdir"]);
    let two = prop::sample::select(vec!["rename", "link", "symlink"]);
    let owned = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<String>>();
    prop_oneof![
        (one, path.clone()).prop_map(move |(name, path)| owned(&[name, &path])),
        (two, path.clone(), path.clone()).prop_map(move |(name, from, to)| owned(&[name, &from, &to])),
        path.clone().prop_map(move |path| owned(&["mkdir", &path, "0755"])),
        (path, prop::sample::select(vec!["0x0", "0x202", "0x20a", "0x602"])).prop_map(move |(path, flags)| owned(&["open", &path, flags, "0644"])),
        (fd.clone(), prop::sample::select(vec!["close", "dup"])).prop_map(move |(fd, name)| owned(&[name, &fd])),
        (fd.clone(), fd.clone()).prop_map(move |(fd, to)| owned(&["dup2", &fd, &to])),
        fd.clone().prop_map(move |fd| owned(&["write", &fd, "hello"])),
        fd.prop_map(move |fd| owned(&["read", &fd, "4"])),
        Just(owned(&["pipe"])),
    ]
}

/// 決めた回数だけ働き、その後は全て断る置き場所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Failing {
    pub(super) inner: InMemory,
    pub(super) left: usize,
}

impl Failing {
    pub(super) fn turn(&mut self) -> Result<&mut InMemory, StoreError> {
        self.left = self.left.checked_sub(1).ok_or(StoreError::Failed)?;
        Ok(&mut self.inner)
    }
}

impl Store for Failing {
    fn create(&mut self, file: ContentId) -> Result<(), StoreError> {
        self.turn()?.create(file)
    }
    fn size(&self, file: ContentId) -> Result<u64, StoreError> {
        self.inner.size(file)
    }
    fn read(&mut self, file: ContentId, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
        self.turn()?.read(file, at, out)
    }
    fn write(&mut self, file: ContentId, at: u64, data: &[u8]) -> Result<(), StoreError> {
        self.turn()?.write(file, at, data)
    }
    fn resize(&mut self, file: ContentId, size: u64) -> Result<(), StoreError> {
        self.turn()?.resize(file, size)
    }
    fn reserve(&mut self, file: ContentId, span: Range<u64>, grow: bool) -> Result<(), StoreError> {
        self.turn()?.reserve(file, span, grow)
    }
    fn punch(&mut self, file: ContentId, span: Range<u64>) -> Result<(), StoreError> {
        self.turn()?.punch(file, span)
    }
    fn held(&self, file: ContentId) -> Result<u64, StoreError> {
        self.inner.held(file)
    }
    fn next(&self, file: ContentId, at: u64, side: Side) -> Result<Option<u64>, StoreError> {
        self.inner.next(file, at, side)
    }
    fn space(&self) -> Space {
        self.inner.space()
    }
    fn remove(&mut self, file: ContentId) -> Result<(), StoreError> {
        self.turn()?.remove(file)
    }
}

/// 断った操作は、本物の列のどこでも、何も変えていない。
#[test]
pub(super) fn a_refused_call_changes_nothing() {
    let mut refused = 0;
    for suite in SUITES {
        let mut files = system(room());
        for line in suite.lines() {
            if line.starts_with("case ") {
                files = system(room());
                continue;
            }
            let words: Vec<&str> = line.split_once(" = ").unwrap().0.split_ascii_whitespace().collect();
            let before = files.clone();
            let Err(error) = call(&mut files, &words, EPOCH) else { continue };
            // (空でないと断る rmdir は、調べるのに読んでいる)
            if !(words[0] == "rmdir" && error == Refusal::NotEmpty.into()) {
                refused += 1;
                assert!(files == before, "{words:?}: {before:#?} から {files:#?}");
            }
        }
    }
    assert!(refused > 10_000, "{refused}");
}

proptest! {
    /// 置き場所がどこで失敗しても、内部の表は合っている。
    #[test]
    fn a_failed_store_leaves_the_tables_whole(left in 0..12_usize, operations in prop::collection::vec(operation(), 0..60)) {
        let mut files = system(Failing { inner: room(), left });
        for words in operations {
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            let answer = call(&mut files, &words, EPOCH);
            prop_assert!(!matches!(answer, Err(Failure::Broken(_))), "{:?}: {:?}", words, answer);
            prop_assert_eq!(files.audit(), Ok(()), "{:?}", words);
            for path in ["a", "b", "a/b", "b/a"] {
                prop_assert_ne!(files.stat(here(path), Links::Follow), Err(Refusal::Io.into()), "{:?} の後の {}: 内容が無い", words, path);
            }
        }
    }

    /// どんな操作の列の後でも、内部の表が合っている。
    #[test]
    fn the_tables_agree_after_any_operations(operations in prop::collection::vec(operation(), 0..60)) {
        let mut files = system(room());
        for words in operations {
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            if let Err(Failure::Broken(what)) = call(&mut files, &words, EPOCH) {
                return Err(TestCaseError::fail(format!("{words:?}: {what}")));
            }
            prop_assert_eq!(files.audit(), Ok(()), "{:?}", words);
        }
    }

    /// プロセスを増やし、替え、終え、プログラムを入れ替える間に、置き場所がどこで失敗しても、内部の表は合っている。
    #[test]
    fn a_failed_program_leaves_the_tables_whole(left in 0..60_usize, turns in prop::collection::vec((operation(), prop::option::of(prop::sample::select(vec!["a", "b", "a/b", "/bin/a", "/proc/self/exe", "/proc/3/exe"])), prop::option::of((0..4_u8, 2..6_u32))), 0..60)) {
        let mut files = system(Failing { inner: room(), left });
        let ready = files.show_processes(USER).and_then(|()| files.install(b"/bin/a", USER, b"hello")).and_then(|()| files.settle(b"/home/a", USER, USER, 0o755));
        prop_assert_eq!(files.audit(), Ok(()), "{:?}", ready);
        let (mut live, mut ended, mut now) = (BTreeSet::from([2]), BTreeSet::new(), 2);
        for (words, name, step) in turns.into_iter().filter(|_| ready.is_ok()) {
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            let changed = call(&mut files, &words, EPOCH).map(|_| ());
            let run = name.map_or(Ok(()), |name| {
                let program = files.executable(here(name), LastLink::Follow)?;
                files.code(&program)?;
                files.run(program.clone())?;
                if files.program() == Some(program) { Ok(()) } else { Err(Failure::Broken("動いているプログラムが違う")) }
            });
            let moved = match step {
                Some((0, child)) if !live.contains(&child) && !ended.contains(&child) => {
                    live.insert(child);
                    files.fork(Process(child)).and_then(|()| files.reveal(Process(child), USER))
                }
                Some((1, next)) if live.contains(&next) => {
                    now = next;
                    files.switch(Process(next))
                }
                Some((2, next)) if live.contains(&next) && next != now => {
                    let moved = files.exit(Process(next));
                    // (閉じる途中で失敗すれば、まだ終わっていない)
                    if moved.is_err() {
                        prop_assert_eq!(files.audit(), Ok(()));
                        return Ok(());
                    }
                    live.remove(&now);
                    ended.insert(now);
                    now = next;
                    moved
                }
                Some((3, gone)) if ended.remove(&gone) => files.forget(Process(gone)),
                Some(_) | None => Ok(()),
            };
            prop_assert!([&changed, &run, &moved].iter().all(|answer| !matches!(answer, Err(Failure::Broken(_)))), "{:?} {:?} {:?}: {:?} {:?} {:?}", words, name, step, changed, run, moved);
            prop_assert_eq!(files.audit(), Ok(()), "{:?} {:?} {:?}", words, name, step);
        }
    }
}

/// 子は開いたものの位置とパイプを親と分け合い、番号・居る所・umask・プログラムは分け合わない。
#[test]
pub(super) fn processes_share_what_was_open() {
    let (parent, child) = (Process(2), Process(3));
    let mut files = system(room());
    files.show_processes(USER).unwrap();
    files.install(b"/bin/a", USER, b"hello").unwrap();
    files.settle(b"/home/a", USER, USER, 0o755).unwrap();
    files.make_directory(here("d"), 0o755).unwrap();
    let fd = open(&mut files, "f", 0x202, 0o644).unwrap();
    files.write(fd, b"0123456789").unwrap();
    files.seek(fd, 0, Whence::Start).unwrap();
    let (read, write) = files.pipe().unwrap();
    files.fork(child).unwrap();
    files.reveal(child, USER).unwrap();
    // 居ないプロセスへは替えられず、何も変わらない。居る番号は増やせず、除けない。
    let before = files.clone();
    assert!(matches!(files.switch(Process(9)), Err(Failure::Broken(_))) && matches!(files.fork(child), Err(Failure::Broken(_))) && matches!(files.forget(child), Err(Failure::Broken(_))));
    assert_eq!(files, before);

    files.switch(child).unwrap();
    let mut four = [0; 4];
    assert_eq!((files.read(fd, &mut four), four), (Ok(4), *b"0123"));
    files.close(read).unwrap();
    files.enter(here("d")).unwrap();
    files.umask(0o077);
    files.write(write, b"xy").unwrap();
    let link = |files: &mut Files<InMemory>, name: &str| files.link_target(here(name)).map(std::borrow::Cow::into_owned);
    assert_eq!([link(&mut files, "/proc/self"), link(&mut files, "/proc/3/exe")], [Ok(b"3".to_vec()), Ok(b"/bin/a".to_vec())]);
    files.switch(parent).unwrap();
    assert_eq!(link(&mut files, "/proc/self"), Ok(b"2".to_vec()));
    assert_eq!((files.read(fd, &mut four), four), (Ok(4), *b"4567"));
    assert_eq!((files.umask(0o022), files.stat(here("f"), Links::Follow).map(|stat| stat.size)), (0o022, Ok(10)));

    // 書く側は、子が終わるまで開いている。
    files.close(write).unwrap();
    assert_eq!((files.read(read, &mut four), &four[..2]), (Ok(2), &b"xy"[..]));
    assert_eq!(files.read(read, &mut four), Err(Refusal::WouldBlock.into()));
    files.switch(child).unwrap();
    files.exit(parent).unwrap();
    assert_eq!(files.read(read, &mut four), Ok(0));
    assert_eq!(link(&mut files, "/proc/3/exe"), Err(Refusal::NoEntry.into()));
    files.forget(child).unwrap();
    assert!(matches!(files.forget(child), Err(Failure::Broken(_))));
    files.audit().unwrap();
}
