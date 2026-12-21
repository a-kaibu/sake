//! 開いているファイルの表 (`svc::files::Files`) を、鍵から開いたファイルへの写像と道筋ごとの長さの模型と
//! 比べる。開く・位置を変える・要求を始める・終える・閉じる・全て閉じるの任意の並びで、共有の衝突、
//! 位置、長さ、ホストでファイルを閉じる時と順が模型と同じである。

#[cfg(test)]
mod files {
    use std::collections::BTreeMap;

    use kome::{Instant, IoId};
    use proptest::prelude::*;
    use sake::host::{Change, FileToken, Finished, HostPath, Listed, OpenHow, Opened, Ready, Relocation, Namespace, Transfers, StorageError, Ticket, Transfer};
    use sake::svc::files::{FileKey, Files, Share};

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
        handles: u32,
        in_flight: u32,
    }

    #[derive(Clone, Debug)]
    enum Op {
        Insert { path: usize, read: bool, write: bool, share: (bool, bool, bool), len: u64 },
        Seek(usize, u64),
        Begin(usize),
        End { at: usize, advance: u64, wrote: Option<u64> },
        Close(usize),
        Duplicate(usize),
        CloseAll,
        /// 記憶域でファイル (`Ok`) かディレクトリ (`Err`、d と e) を移した。
        Moved(Result<(usize, usize), (usize, usize)>),
        Replaced(usize, u64),
        /// 時刻と番号の操作。
        Stamp(usize, StampOp),
        /// 閉じていないファイルの長さを時刻つきで変えた。
        Resize(usize, u64, u64),
    }

    /// 時刻と番号の表への操作 (時刻つき)。
    #[derive(Clone, Copy, Debug)]
    enum StampOp {
        Asked(u64),
        Born(u64),
        Copied { from: usize, now: u64 },
        Removed,
    }

    /// 時刻と番号の模型: 道筋ごとの (作った時刻、書いた時刻、番号) と、最後に渡した番号。
    #[derive(Default)]
    struct Stamped {
        known: BTreeMap<usize, (u64, u64, u64)>,
        last: u64,
    }

    impl Stamped {
        fn born(&mut self, at: usize, now: u64) -> (u64, u64, u64) {
            self.last += 1;
            self.known.insert(at, (now, now, self.last));
            (now, now, self.last)
        }

        fn of(&mut self, at: usize, now: u64) -> (u64, u64, u64) {
            self.known.get(&at).copied().unwrap_or_else(|| self.born(at, now))
        }

        fn wrote(&mut self, at: usize, now: u64) {
            let (created, _, number) = self.of(at, now);
            self.known.insert(at, (created, now, number));
        }
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            4 => (0usize..PATHS.len(), any::<bool>(), any::<bool>(), any::<(bool, bool, bool)>(), 0u64..64)
                .prop_map(|(path, read, write, share, len)| Op::Insert { path, read, write, share, len }),
            2 => (0usize..8, 0u64..128).prop_map(|(at, position)| Op::Seek(at, position)),
            3 => (0usize..8).prop_map(Op::Begin),
            3 => (0usize..8, 0u64..32, proptest::option::of(0u64..1000)).prop_map(|(at, advance, wrote)| Op::End { at, advance, wrote }),
            3 => (0usize..8).prop_map(Op::Close),
            2 => (0usize..8).prop_map(Op::Duplicate),
            1 => Just(Op::CloseAll),
            2 => (0usize..PATHS.len(), 0usize..PATHS.len()).prop_map(|pair| Op::Moved(Ok(pair))),
            1 => (0usize..DIRS.len(), 0usize..DIRS.len()).prop_map(|pair| Op::Moved(Err(pair))),
            1 => (0usize..PATHS.len(), 0u64..64).prop_map(|(at, len)| Op::Replaced(at, len)),
            1 => (0usize..8, 0u64..64, 0u64..1000).prop_map(|(at, len, now)| Op::Resize(at, len, now)),
            4 => (0usize..PATHS.len(), prop_oneof![
                (0u64..1000).prop_map(StampOp::Asked),
                (0u64..1000).prop_map(StampOp::Born),
                (0usize..PATHS.len(), 0u64..1000).prop_map(|(from, now)| StampOp::Copied { from, now }),
                Just(StampOp::Removed),
            ]).prop_map(|(at, op)| Op::Stamp(at, op)),
        ]
    }

    /// ファイルの道筋。ディレクトリ d と e の下のものは、ディレクトリを移しても同じ表の中の道筋になる。
    const PATHS: [&[&str]; 6] = [&["a"], &["b"], &["d", "a"], &["d", "b"], &["e", "a"], &["e", "b"]];
    /// ディレクトリの道筋。
    const DIRS: [&[&str]; 2] = [&["d"], &["e"]];

    fn named(parts: &[&str]) -> HostPath {
        HostPath::new(parts.iter().map(|part| sake::text::Wtf8::from(*part)).collect())
    }

    fn path(index: usize) -> HostPath {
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
        !model.values().filter(|file| file.handles > 0 && file.path == at).all(|file| allows(file.share, read, write) && allows(share, file.read, file.write))
    }

    /// 閉じられて要求も無ければ、表から外してホストでも閉じる。同じ道筋が他に無ければ長さも忘れる。
    fn sweep(model: &mut BTreeMap<FileKey, Model>, lengths: &mut BTreeMap<usize, u64>, closes: &mut Vec<FileToken>, key: FileKey) {
        if let Some(file) = model.get(&key).filter(|file| file.handles == 0 && file.in_flight == 0).cloned() {
            model.remove(&key);
            closes.push(file.token);
            if !model.values().any(|other| other.path == file.path) {
                lengths.remove(&file.path);
            }
        }
    }

    proptest! {
        #[test]
        fn open_files_follow_the_model(ops in prop::collection::vec(op(), 0..64)) {
            let mut files = Files::default();
            let mut stamped = Stamped::default();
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
                        model.insert(key, Model { token: FileToken(token), path: at, read, write, share, position: 0, handles: 1, in_flight: 0 });
                        lengths.insert(at, len);
                        keys.push(key);
                    }
                    Op::Seek(at, position) => if let Some(&key) = keys.get(at) {
                        files.seek(key, position);
                        if let Some(file) = model.get_mut(&key).filter(|file| file.handles > 0) {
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
                            if let Some(now) = wrote {
                                if let Some(len) = lengths.get_mut(&file.path) {
                                    *len = (*len).max(file.position);
                                }
                                stamped.wrote(file.path, now);
                            }
                            sweep(&mut model, &mut lengths, &mut closes, key);
                        }
                    },
                    Op::Close(at) => if let Some(&key) = keys.get(at) {
                        files.close(key, &mut storage);
                        if let Some(file) = model.get_mut(&key) {
                            file.handles = file.handles.saturating_sub(1);
                        }
                        sweep(&mut model, &mut lengths, &mut closes, key);
                    },
                    Op::Duplicate(at) => if let Some(&key) = keys.get(at) {
                        files.duplicated(key);
                        if let Some(file) = model.get_mut(&key).filter(|file| file.handles > 0) {
                            file.handles = file.handles.saturating_add(1);
                        }
                    },
                    Op::CloseAll => {
                        files.close_all(&mut storage);
                        closes.extend(core::mem::take(&mut model).into_values().map(|file| file.token));
                    }
                    Op::Moved(pair) => {
                        let (from, to) = match pair {
                            Ok((from, to)) => (*PATHS.get(from).unwrap(), *PATHS.get(to).unwrap()),
                            Err((from, to)) => (*DIRS.get(from).unwrap(), *DIRS.get(to).unwrap()),
                        };
                        let target = PATHS.iter().position(|other| *other == to);
                        if target.is_some_and(|target| model.values().any(|file| file.path == target)) || from == to {
                            continue;
                        }
                        files.renamed(&named(from), &named(to));
                        if let Some(target) = target {
                            lengths.remove(&target);
                        }
                        for file in model.values_mut() {
                            file.path = rebased(file.path, from, to);
                        }
                        lengths = core::mem::take(&mut lengths).into_iter().map(|(at, len)| (rebased(at, from, to), len)).collect();
                        if let Some(target) = target {
                            stamped.known.remove(&target);
                        }
                        stamped.known = core::mem::take(&mut stamped.known).into_iter().map(|(at, stamp)| (rebased(at, from, to), stamp)).collect();
                    }
                    Op::Resize(at, len, now) => if let Some(&key) = keys.get(at) {
                        files.resize(key, len, now);
                        if let Some(file) = model.get(&key) {
                            lengths.insert(file.path, len);
                            stamped.wrote(file.path, now);
                        }
                    },
                    Op::Stamp(at, op) => match op {
                        StampOp::Asked(now) => {
                            let stamp = files.stamps().of(&path(at), now);
                            prop_assert_eq!((stamp.created, stamp.written, stamp.number), stamped.of(at, now));
                        }
                        StampOp::Born(now) => {
                            let stamp = files.stamps().born(path(at), now);
                            prop_assert_eq!((stamp.created, stamp.written, stamp.number), stamped.born(at, now));
                        }
                        StampOp::Copied { from, now } => {
                            files.stamps().copied(&path(from), &path(at), now);
                            let (_, written, _) = stamped.of(from, now);
                            let (created, _, number) = stamped.of(at, now);
                            stamped.known.insert(at, (created, written, number));
                        }
                        StampOp::Removed => {
                            files.unmark(&path(at));
                            stamped.known.remove(&at);
                        }
                    },
                    Op::Replaced(at, len) => {
                        files.replaced(&path(at), len);
                        if let Some(known) = lengths.get_mut(&at) {
                            *known = len;
                        }
                    }
                }
                prop_assert_eq!(&storage.0, &closes);
                prop_assert_eq!(files.len(), model.len());
                prop_assert_eq!(files.is_empty(), model.is_empty());
                for (dir, parts) in DIRS.iter().enumerate() {
                    let below = model.values().any(|file| file.handles > 0 && PATHS.get(file.path).unwrap().starts_with(parts));
                    prop_assert_eq!(files.held_below(&named(parts)), below, "{}", dir);
                }
                for at in 0..PATHS.len() {
                    prop_assert_eq!(files.in_table(&path(at)), model.values().any(|file| file.path == at));
                    let shares: Vec<Share> = model.values().filter(|file| file.handles > 0 && file.path == at).map(|file| file.share).collect();
                    prop_assert_eq!(files.shares(&path(at)), shares);
                }
                for &key in &keys {
                    let held = model.get(&key).filter(|file| file.handles > 0);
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
            }
        }

        #[test]
        fn advancing_saturates(start in any::<u64>(), by in any::<u64>()) {
            let mut files = Files::default();
            let key = files.insert(FileToken(1), path(0), true, false, Share { read: true, write: true, delete: false }, 0);
            files.seek(key, start);
            let mut storage = Closes::default();
            files.begin(key);
            files.end(key, by, None, &mut storage);
            prop_assert_eq!(files.get(key).map(sake::svc::files::OpenFile::position), Some(start.saturating_add(by)));
        }
    }
}
