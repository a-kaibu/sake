//! 開いているファイルの表 (`svc::files::Files`) を、鍵から開いたファイルへの写像と道筋ごとの長さの模型と
//! 比べる。開く・位置を変える・要求を始める・終える・長さを変える・閉じる・全て閉じるの任意の並びで、伝える変化、共有の衝突、
//! 位置、長さ、ホストでファイルを閉じる時と順が模型と同じである。

#[cfg(test)]
mod files {
    use std::collections::BTreeMap;

    use kome::{Instant, IoId};
    use proptest::prelude::*;
    use sake::host::{Change, FileToken, Finished, FoldedPath, HostPath, Listed, OpenHow, Opened, Ready, Relocation, Namespace, Transfers, StorageError, Ticket, Transfer};
    use sake::svc::files::{FileKey, Files, Hold, Share, Span, Usage, Written};

    /// 閉じたファイルを順に覚えるだけの記憶域。
    #[derive(Default)]
    struct Closes(Vec<FileToken>);

    impl Namespace for Closes {
        fn open(&mut self, _: &HostPath, _: OpenHow) -> Result<Opened, StorageError> {
            Err(StorageError::NotFound)
        }
        fn change(&mut self, _: &HostPath, _: Change) -> Result<(), StorageError> {
            Err(StorageError::NotFound)
        }
        fn relocate(&mut self, _: &HostPath, _: &HostPath, _: Relocation) -> Result<u64, StorageError> {
            Err(StorageError::NotFound)
        }
        fn list(&mut self, _: &HostPath) -> Result<Vec<Listed>, StorageError> {
            Err(StorageError::NotFound)
        }
        fn close(&mut self, file: FileToken) {
            self.0.push(file);
        }
    }

    impl Transfers for Closes {
        fn submit(&mut self, _: Ticket, _: Transfer, _: Instant) {}
        fn cancel(&mut self, _: IoId, _: Instant) {}
        fn poll(&mut self, _: Instant) -> Option<Finished> {
            None
        }
        fn next_ready(&mut self) -> Ready {
            Ready::Idle
        }
        fn await_ready(&mut self, _: Option<Instant>) {}
    
    }

    #[derive(Clone, Debug)]
    struct Model {
        token: FileToken,
        path: usize,
        read: bool,
        write: bool,
        share: Share,
        position: u64,
        held: bool,
        in_flight: u32,
        /// 掛けた錠の始まりと長さと、排他か (掛けた順)。
        locks: Vec<((u64, u64), bool)>,
        /// 前に伝えた後で、このハンドルが 1 バイト以上書いたか。
        wrote: bool,
        /// 前に伝えた後で、このハンドルの書き込みがファイルを伸ばしたか。
        grew: bool,
    }

    #[derive(Clone, Debug)]
    enum Op {
        Insert { path: usize, read: bool, write: bool, share: (bool, bool, bool), len: u64 },
        Seek(usize, u64),
        Begin(usize),
        End { at: usize, advance: u64, wrote: bool },
        Resize(usize, u64),
        FinishReading(usize, u64),
        Close(usize),
        CloseAll,
        /// 記憶域でファイル (`Ok`) かディレクトリ (`Err`、d と e) を移した。
        Moved(Result<(usize, usize), (usize, usize)>),
        Replaced(usize, u64),
        /// 錠を (真なら排他で) 掛ける。
        Lock(usize, (u64, u64), bool),
        /// 錠を外す。
        Unlock(usize, (u64, u64)),
    }

    /// 小さな範囲 (長さ 0 も、64 ビットの終わりに着くものも)。
    fn span() -> impl Strategy<Value = (u64, u64)> {
        (prop_oneof![9 => 0u64..8, 1 => (u64::MAX - 3)..(u64::MAX - 2)], 0u64..4)
    }

    /// 二つの範囲がぶつかるか: 共有するバイトがあるか、長さ 0 のものが相手の二つのバイトの間にある。
    fn overlap((a, a_len): (u64, u64), (b, b_len): (u64, u64)) -> bool {
        let covers = |start: u64, len: u64, at: u64| (0..len).any(|by| start.checked_add(by) == Some(at));
        match (a_len, b_len) {
            (0, 0) => false,
            (0, _) => a > b && covers(b, b_len, a),
            (_, 0) => b > a && covers(a, a_len, b),
            _ => (0..a_len).any(|by| a.checked_add(by).is_some_and(|at| covers(b, b_len, at))),
        }
    }

    /// 道筋 `at` のファイルの範囲 `asked` とぶつかる錠を、掛けたのが鍵 `key` のハンドルかと、排他かで並べる。
    fn met(model: &BTreeMap<FileKey, Model>, at: usize, key: Option<FileKey>, asked: (u64, u64)) -> Vec<(bool, bool)> {
        let held = model.iter().filter(|(_, file)| file.held && file.path == at);
        held.flat_map(|(owner, file)| file.locks.iter().filter(|(lock, _)| overlap(*lock, asked)).map(move |(_, exclusive)| (Some(*owner) == key, *exclusive))).collect()
    }

    /// 錠とぶつかる範囲を鍵 `key` のハンドルで使えないか: 読めるのは他人の排他の錠が無いとき、書けるのは自分の排他の錠だけのとき。
    fn barred(model: &BTreeMap<FileKey, Model>, at: usize, key: Option<FileKey>, asked: (u64, u64), usage: Usage) -> bool {
        met(model, at, key, asked).contains(&(false, true)) || (usage == Usage::Write && met(model, at, key, asked).iter().any(|(_, exclusive)| !exclusive))
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            4 => (0usize..PATHS.len(), any::<bool>(), any::<bool>(), any::<(bool, bool, bool)>(), 0u64..64)
                .prop_map(|(path, read, write, share, len)| Op::Insert { path, read, write, share, len }),
            2 => (0usize..8, 0u64..128).prop_map(|(at, position)| Op::Seek(at, position)),
            3 => (0usize..8).prop_map(Op::Begin),
            3 => (0usize..8, 0u64..32, any::<bool>()).prop_map(|(at, advance, wrote)| Op::End { at, advance, wrote }),
            2 => (0usize..8, 0u64..64).prop_map(|(at, len)| Op::Resize(at, len)),
            1 => (0usize..8, 0u64..32).prop_map(|(at, read)| Op::FinishReading(at, read)),
            3 => (0usize..8).prop_map(Op::Close),
            1 => Just(Op::CloseAll),
            2 => (0usize..PATHS.len(), 0usize..PATHS.len()).prop_map(|pair| Op::Moved(Ok(pair))),
            1 => (0usize..DIRS.len(), 0usize..DIRS.len()).prop_map(|pair| Op::Moved(Err(pair))),
            1 => (0usize..PATHS.len(), 0u64..64).prop_map(|(at, len)| Op::Replaced(at, len)),
            4 => (0usize..8, span(), any::<bool>()).prop_map(|(at, span, exclusive)| Op::Lock(at, span, exclusive)),
            2 => (0usize..8, span()).prop_map(|(at, span)| Op::Unlock(at, span)),
        ]
    }

    /// ファイルの道筋。ディレクトリ d と e の下のものは、ディレクトリを移しても同じ表の中の道筋になる。
    const PATHS: [&[&str]; 6] = [&["a"], &["b"], &["d", "a"], &["d", "b"], &["e", "a"], &["e", "b"]];
    /// ディレクトリの道筋。
    const DIRS: [&[&str]; 2] = [&["d"], &["e"]];

    fn named(parts: &[&str]) -> FoldedPath {
        HostPath::new(parts.iter().map(|part| sake::text::Wtf8::from(*part)).collect()).folded()
    }

    fn path(index: usize) -> FoldedPath {
        named(PATHS.get(index).unwrap())
    }

    /// 道筋 `at` を、`from` の下なら `to` の下へ付け替えた道筋の番号。
    fn rebased(at: usize, from: &[&str], to: &[&str]) -> usize {
        let parts = PATHS.get(at).unwrap();
        match parts.strip_prefix(from) {
            Some(rest) => {
                let moved: Vec<&str> = to.iter().chain(rest).copied().collect();
                PATHS.iter().position(|other| *other == moved.as_slice()).unwrap()
            }
            None => at,
        }
    }

    /// `share` が、読み `read` と書き `write` を求めるアクセスを許すか。
    fn allows(share: Share, read: bool, write: bool) -> bool {
        (!read || share.read) && (!write || share.write)
    }

    /// 衝突するのは、ゲストが閉じていない同じ道筋のファイルのどれかと、互いのアクセスを互いの共有が許し合わないとき。
    fn conflicts(model: &BTreeMap<FileKey, Model>, at: usize, read: bool, write: bool, share: Share) -> bool {
        !model.values().filter(|file| file.held && file.path == at).all(|file| allows(file.share, read, write) && allows(share, file.read, file.write))
    }

    /// 閉じられて要求も無ければ、表から外してホストでも閉じる。同じ道筋が他に無ければ長さも忘れる。
    fn sweep(model: &mut BTreeMap<FileKey, Model>, lengths: &mut BTreeMap<usize, u64>, closes: &mut Vec<FileToken>, key: FileKey) {
        if let Some(file) = model.get(&key).filter(|file| !file.held && file.in_flight == 0).cloned() {
            model.remove(&key);
            closes.push(file.token);
            if !model.values().any(|other| other.path == file.path) {
                lengths.remove(&file.path);
            }
        }
    }

    /// 模型の鍵 `key` のハンドルで範囲 `asked` に錠を掛け、掛けたかを返す。排他は何の錠とも重ならず、共有は読める所に掛かる。
    fn lock(model: &mut BTreeMap<FileKey, Model>, key: FileKey, asked: (u64, u64), exclusive: bool) -> bool {
        let free = model.get(&key).filter(|file| file.held).is_some_and(|file| {
            if exclusive { met(model, file.path, None, asked).is_empty() } else { !barred(model, file.path, Some(key), asked, Usage::Read) }
        });
        if let Some(file) = model.get_mut(&key).filter(|_| free) {
            file.locks.push((asked, exclusive));
        }
        free
    }

    /// 模型の鍵 `key` のハンドルの、範囲 `asked` と同じ錠を (排他のものから) 一つ外し、外したかを返す。
    fn unlock(model: &mut BTreeMap<FileKey, Model>, key: FileKey, asked: (u64, u64)) -> bool {
        let Some(file) = model.get_mut(&key).filter(|file| file.held) else { return false };
        let same = file.locks.iter().enumerate().filter(|(_, (lock, _))| *lock == asked);
        let found = same.max_by_key(|(at, (_, exclusive))| (*exclusive, std::cmp::Reverse(*at))).map(|(at, _)| at);
        found.map(|at| file.locks.remove(at)).is_some()
    }

    /// 模型の全てのファイルを鍵の順に閉じる。
    fn close_all(model: &mut BTreeMap<FileKey, Model>, lengths: &mut BTreeMap<usize, u64>, closes: &mut Vec<FileToken>) {
        closes.extend(core::mem::take(model).into_values().map(|file| file.token));
        lengths.clear();
    }

    /// どの道筋とどの鍵についても、いくつかの範囲を錠が拒むかが模型と同じ。
    fn locks_follow(files: &Files, model: &BTreeMap<FileKey, Model>, keys: &[FileKey]) -> Result<(), TestCaseError> {
        for asked in [(0, 2), (1, 1), (2, 0), (3, 9), (u64::MAX, 1)] {
            let span = Span::new(asked.0, asked.1).unwrap();
            for usage in [Usage::Read, Usage::Write] {
                for at in 0..PATHS.len() {
                    prop_assert_eq!(files.locked(&path(at), span, usage), barred(model, at, None, asked, usage));
                }
                for &key in keys {
                    let expected = model.get(&key).filter(|file| file.held).is_some_and(|file| barred(model, file.path, Some(key), asked, usage));
                    prop_assert_eq!(files.barred(key, span, usage), expected);
                }
            }
        }
        Ok(())
    }

    /// 移す先を開いたものが無く、同じ名前でもなければ、記憶域でファイル (`Ok`) かディレクトリ (`Err`) を移したことを表と模型へ伝える。
    fn moved(files: &mut Files, model: &mut BTreeMap<FileKey, Model>, lengths: &mut BTreeMap<usize, u64>, pair: Result<(usize, usize), (usize, usize)>) {
        let (from, to) = match pair {
            Ok((from, to)) => (*PATHS.get(from).unwrap(), *PATHS.get(to).unwrap()),
            Err((from, to)) => (*DIRS.get(from).unwrap(), *DIRS.get(to).unwrap()),
        };
        let target = PATHS.iter().position(|other| *other == to);
        if target.is_some_and(|target| model.values().any(|file| file.path == target)) || from == to {
            return;
        }
        files.renamed(&named(from), &named(to));
        if let Some(target) = target {
            lengths.remove(&target);
        }
        for file in model.values_mut() {
            file.path = rebased(file.path, from, to);
        }
        *lengths = core::mem::take(lengths).into_iter().map(|(at, len)| (rebased(at, from, to), len)).collect();
    }

    /// どの鍵も、開いている間はモデルと同じ状態を見せる。
    fn handles_follow(files: &Files, model: &BTreeMap<FileKey, Model>, lengths: &BTreeMap<usize, u64>, keys: &[FileKey]) -> Result<(), TestCaseError> {
        for &key in keys {
            let held = model.get(&key).filter(|file| file.held);
            let got = files.get(key);
            prop_assert_eq!(got.is_some(), held.is_some());
            if let (Some(got), Some(file)) = (got, held) {
                prop_assert_eq!(got.token(), file.token);
                prop_assert_eq!(got.readable(), file.read);
                prop_assert_eq!(got.writable(), file.write);
                prop_assert_eq!(got.position(), file.position);
                prop_assert_eq!(got.busy(), file.in_flight > 0);
                prop_assert_eq!(files.length(key), lengths.get(&file.path).copied());
            }
        }
        Ok(())
    }

    proptest! {
        #[test]
        fn open_files_follow_the_model(ops in prop::collection::vec(op(), 0..64)) {
            let mut files = Files::default();
            let mut storage = Closes::default();
            let mut model: BTreeMap<FileKey, Model> = BTreeMap::new();
            let mut lengths: BTreeMap<usize, u64> = BTreeMap::new();
            let mut closes = Vec::new();
            let mut keys: Vec<FileKey> = Vec::new();
            let mut token = 0u64;
            for op in ops {
                match op {
                    Op::Insert { path: at, read, write, share: (share_read, share_write, share_delete), len } => {
                        let share = Share { read: share_read, write: share_write, delete: share_delete };
                        prop_assert_eq!(files.conflicts(&path(at), read, write, share), conflicts(&model, at, read, write, share));
                        token = token.wrapping_add(1);
                        let key = files.insert(FileToken(token), path(at), read, write, share, len);
                        prop_assert!(!model.contains_key(&key), "鍵は開いている間一意");
                        model.insert(key, Model { token: FileToken(token), path: at, read, write, share, position: 0, held: true, in_flight: 0, wrote: false, grew: false, locks: Vec::new() });
                        lengths.insert(at, len);
                        keys.push(key);
                    }
                    Op::Seek(at, position) => if let Some(&key) = keys.get(at) {
                        files.seek(key, position);
                        if let Some(file) = model.get_mut(&key).filter(|file| file.held) {
                            file.position = position;
                        }
                    },
                    Op::Begin(at) => if let Some(&key) = keys.get(at) {
                        files.begin(key);
                        if let Some(file) = model.get_mut(&key) {
                            file.in_flight = file.in_flight.saturating_add(1);
                        }
                    },
                    Op::End { at, advance, wrote } => if let Some(&key) = keys.get(at) {
                        files.end(key, advance, wrote, &mut storage);
                        if let Some(file) = model.get_mut(&key) {
                            file.in_flight = file.in_flight.saturating_sub(1);
                            file.position = file.position.saturating_add(advance);
                            if wrote && advance > 0 {
                                file.wrote = true;
                                let len = lengths.get_mut(&file.path).unwrap();
                                file.grew |= file.position > *len;
                                *len = (*len).max(file.position);
                            }
                            sweep(&mut model, &mut lengths, &mut closes, key);
                        }
                    },
                    Op::Resize(at, len) => if let Some(&key) = keys.get(at) {
                        // 長さを変えるとすぐ伝わり、前に書いた分もここで伝わる。
                        let expected = model.get_mut(&key).map(|file| {
                            let before = lengths.insert(file.path, len).unwrap();
                            let sized = file.grew || before != len;
                            (file.wrote, file.grew) = (false, false);
                            Written { path: path(file.path), sized, archived: false }
                        });
                        prop_assert_eq!(files.resize(key, len), expected);
                    },
                    Op::FinishReading(at, read) => if let Some(&key) = keys.get(at) && model.get(&key).is_some_and(|file| !file.wrote) {
                        files.finish_reading(key, read, &mut storage);
                        if let Some(file) = model.get_mut(&key) {
                            file.in_flight = file.in_flight.saturating_sub(1);
                            file.position = file.position.saturating_add(read);
                            file.held = false;
                        }
                        sweep(&mut model, &mut lengths, &mut closes, key);
                    },
                    Op::Close(at) => if let Some(&key) = keys.get(at) {
                        // 書いたハンドルを閉じると、書いたことを一度だけ伝える。
                        let expected = model.get(&key).filter(|file| file.wrote).map(|file| Written { path: path(file.path), sized: file.grew, archived: false });
                        prop_assert_eq!(files.close(key, &mut storage), expected);
                        if let Some(file) = model.get_mut(&key) {
                            file.held = false;
                        }
                        sweep(&mut model, &mut lengths, &mut closes, key);
                    },
                    Op::CloseAll => {
                        files.close_all(&mut storage);
                        close_all(&mut model, &mut lengths, &mut closes);
                    }
                    Op::Moved(pair) => moved(&mut files, &mut model, &mut lengths, pair),
                    Op::Replaced(at, len) => {
                        files.replaced(&path(at), len);
                        if let Some(known) = lengths.get_mut(&at) {
                            *known = len;
                        }
                    }
                    Op::Lock(at, asked, exclusive) => if let Some(&key) = keys.get(at) {
                        let hold = if exclusive { Hold::Exclusive } else { Hold::Shared };
                        prop_assert_eq!(files.lock(key, Span::new(asked.0, asked.1).unwrap(), hold), lock(&mut model, key, asked, exclusive));
                    },
                    Op::Unlock(at, asked) => if let Some(&key) = keys.get(at) {
                        prop_assert_eq!(files.unlock(key, Span::new(asked.0, asked.1).unwrap()), unlock(&mut model, key, asked));
                    },
                }
                prop_assert_eq!(&storage.0, &closes);
                locks_follow(&files, &model, &keys)?;
                prop_assert_eq!(files.len(), model.len());
                prop_assert_eq!(files.is_empty(), model.is_empty());
                for (dir, parts) in DIRS.iter().enumerate() {
                    let below = model.values().any(|file| file.held && PATHS.get(file.path).unwrap().starts_with(parts));
                    prop_assert_eq!(files.held_below(&named(parts)), below, "{}", dir);
                }
                for at in 0..PATHS.len() {
                    prop_assert_eq!(files.in_table(&path(at)), model.values().any(|file| file.path == at));
                    let shares: Vec<Share> = model.values().filter(|file| file.held && file.path == at).map(|file| file.share).collect();
                    prop_assert_eq!(files.shares(&path(at)), shares);
                }
                handles_follow(&files, &model, &lengths, &keys)?;
            }
        }

        #[test]
        fn closing_everything_drops_the_locks(start in any::<u64>(), len in any::<u64>()) {
            let mut files = Files::default();
            let share = Share { read: true, write: true, delete: false };
            let key = files.insert(FileToken(1), path(0), true, true, share, 0);
            if let Some(span) = Span::new(start, len) {
                prop_assert!(files.lock(key, span, Hold::Exclusive));
                files.close_all(&mut Closes::default());
                prop_assert!(!files.unlock(key, span));
                let again = files.insert(FileToken(2), path(0), true, true, share, 0);
                prop_assert!(files.lock(again, span, Hold::Exclusive));
            }
        }

        #[test]
        fn advancing_saturates(start in any::<u64>(), by in any::<u64>()) {
            let mut files = Files::default();
            let key = files.insert(FileToken(1), path(0), true, false, Share { read: true, write: true, delete: false }, 0);
            files.seek(key, start);
            let mut storage = Closes::default();
            files.begin(key);
            files.end(key, by, false, &mut storage);
            prop_assert_eq!(files.get(key).map(sake::svc::files::OpenFile::position), Some(start.saturating_add(by)));
        }
    }
}
