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
    use sake::svc::stamps::Entry;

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
        End { at: usize, advance: u64, wrote: Option<u64> },
        FinishReading(usize, u64),
        Close(usize),
        Duplicate(usize),
        CloseAll,
        /// 記憶域でファイル (`Ok`) かディレクトリ (`Err`、d と e) を移した。
        Moved { pair: Result<(usize, usize), (usize, usize)>, over: bool, now: u64 },
        Replaced(usize, u64),
        /// 時刻と番号の操作。
        Stamp(usize, StampOp),
        /// 閉じていないファイルの長さを時刻つきで変えた。
        Resize(usize, u64, u64),
        /// 錠を (真なら排他で) 掛ける。
        Lock(usize, (u64, u64), bool),
        /// 錠を外す。
        Unlock(usize, (u64, u64)),
    }

    /// 時刻と番号の表への操作 (時刻つき)。
    #[derive(Clone, Copy, Debug)]
    enum StampOp {
        Asked(u64),
        Born(u64),
        BornDirectory(u64),
        Copied { from: usize, over: bool, now: u64 },
        Removed(u64),
        RemovedDirectory(u64),
    }

    /// 時刻と番号の模型: 道筋ごとの (作った時刻、書いた時刻、番号) と、最後に渡した番号と、空いた名前の (前のファイルの作った時刻、
    /// 空いた時刻) の全て。
    #[derive(Default)]
    struct Stamped {
        known: BTreeMap<Vec<&'static str>, (u64, u64, u64)>,
        last: u64,
        left: BTreeMap<Vec<&'static str>, (u64, u64)>,
    }

    impl Stamped {
        fn fresh(&mut self, at: &[&'static str], created: u64, now: u64) -> (u64, u64, u64) {
            self.last = self.last.saturating_add(1);
            self.known.insert(at.to_vec(), (created, now, self.last));
            (created, now, self.last)
        }

        fn of(&mut self, at: &[&'static str], now: u64) -> (u64, u64, u64) {
            self.known.get(at).copied().unwrap_or_else(|| self.fresh(at, now, now))
        }

        fn wrote(&mut self, at: &[&'static str], now: u64) {
            let (created, _, number) = self.of(at, now);
            self.known.insert(at.to_vec(), (created, now, number));
        }

        fn above(&mut self, at: &[&'static str], now: u64) {
            if let Some((_, above)) = at.split_last() {
                self.wrote(above, now);
            }
        }

        /// 空いてから 15 秒までの名前の、前のファイルの作った時刻。
        fn heir(&self, at: &[&'static str], now: u64) -> Option<u64> {
            self.left.get(at).filter(|(_, gone)| now.saturating_sub(*gone) <= 150_000_000).map(|(created, _)| *created)
        }

        fn born(&mut self, at: &[&'static str], file: bool, now: u64) -> (u64, u64, u64) {
            self.above(at, now);
            let created = self.heir(at, now).filter(|_| file).unwrap_or(now);
            self.fresh(at, created, now)
        }

        fn removed(&mut self, at: &[&'static str], file: bool, now: u64) {
            let (created, _, _) = self.of(at, now);
            self.known.remove(at);
            if file {
                self.left.insert(at.to_vec(), (created, now));
            }
            self.above(at, now);
        }

        fn moved(&mut self, from: &[&'static str], to: &[&'static str], over: bool, now: u64) {
            let (created, written, number) = self.of(from, now);
            if over {
                self.removed(to, true, now);
            }
            self.known.remove(to);
            self.left.insert(from.to_vec(), (created, now));
            self.known = core::mem::take(&mut self.known).into_iter().map(|(at, stamp)| match at.strip_prefix(from) {
                Some(rest) => (to.iter().chain(rest).copied().collect(), stamp),
                None => (at, stamp),
            }).collect();
            if let Some(created) = self.heir(to, now) {
                self.known.insert(to.to_vec(), (created, written, number));
            }
            self.above(from, now);
            self.above(to, now);
        }
    }

    /// 前の操作からの時間: 短いものと、空いた名前を忘れる 15 秒の前後。
    fn clock() -> impl Strategy<Value = u64> {
        prop_oneof![4 => 0u64..1000, 1 => 149_999_500u64..150_000_500]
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
        let held = model.iter().filter(|(_, file)| file.handles > 0 && file.path == at);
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
            3 => (0usize..8, 0u64..32, proptest::option::of(clock())).prop_map(|(at, advance, wrote)| Op::End { at, advance, wrote }),
            1 => (0usize..8, 0u64..32).prop_map(|(at, read)| Op::FinishReading(at, read)),
            3 => (0usize..8).prop_map(Op::Close),
            2 => (0usize..8).prop_map(Op::Duplicate),
            1 => Just(Op::CloseAll),
            2 => (0usize..PATHS.len(), 0usize..PATHS.len(), any::<bool>(), clock()).prop_map(|(from, to, over, now)| Op::Moved { pair: Ok((from, to)), over, now }),
            1 => (0usize..DIRS.len(), 0usize..DIRS.len(), clock()).prop_map(|(from, to, now)| Op::Moved { pair: Err((from, to)), over: false, now }),
            1 => (0usize..PATHS.len(), 0u64..64).prop_map(|(at, len)| Op::Replaced(at, len)),
            1 => (0usize..8, 0u64..64, clock()).prop_map(|(at, len, now)| Op::Resize(at, len, now)),
            4 => (0usize..PATHS.len(), prop_oneof![
                clock().prop_map(StampOp::Asked),
                clock().prop_map(StampOp::Born),
                clock().prop_map(StampOp::BornDirectory),
                (0usize..PATHS.len(), any::<bool>(), clock()).prop_map(|(from, over, now)| StampOp::Copied { from, over, now }),
                clock().prop_map(StampOp::Removed),
                clock().prop_map(StampOp::RemovedDirectory),
            ]).prop_map(|(at, op)| Op::Stamp(at, op)),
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

    /// 時刻の操作 `op` を道筋 `at` に、表と手本の両方へ行い、答えを比べる。
    fn stamp_step(files: &mut Files, stamped: &mut Stamped, tick: &mut impl FnMut(u64) -> u64, at: usize, op: StampOp) -> Result<(), TestCaseError> {
        let parts = *PATHS.get(at).unwrap();
        match op {
            StampOp::Asked(now) => {
                let now = tick(now);
                let stamp = files.stamps().of(&path(at), now);
                prop_assert_eq!((stamp.created, stamp.written, stamp.number), stamped.of(parts, now));
            }
            StampOp::Born(now) => {
                let now = tick(now);
                let stamp = files.stamps().born(path(at), Entry::File, now);
                prop_assert_eq!((stamp.created, stamp.written, stamp.number), stamped.born(parts, true, now));
            }
            StampOp::BornDirectory(now) => {
                let now = tick(now);
                let stamp = files.stamps().born(path(at), Entry::Directory, now);
                prop_assert_eq!((stamp.created, stamp.written, stamp.number), stamped.born(parts, false, now));
            }
            StampOp::Copied { from, over, now } => {
                let now = tick(now);
                files.stamps().wrote_copy(&path(from), &path(at), over, now);
                let (_, written, _) = stamped.of(PATHS.get(from).unwrap(), now);
                let (created, _, number) = if over { stamped.of(parts, now) } else { stamped.born(parts, true, now) };
                stamped.known.insert(parts.to_vec(), (created, written, number));
            }
            StampOp::Removed(now) => {
                let now = tick(now);
                files.removed(&path(at), Entry::File, now);
                stamped.removed(parts, true, now);
            }
            StampOp::RemovedDirectory(now) => {
                let now = tick(now);
                files.removed(&path(at), Entry::Directory, now);
                stamped.removed(parts, false, now);
            }
        }
        Ok(())
    }

    /// 表のファイル・共有・長さが手本と同じ。
    fn same_tables(files: &Files, model: &BTreeMap<FileKey, Model>, lengths: &BTreeMap<usize, u64>, keys: &[FileKey]) -> Result<(), TestCaseError> {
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
        for &key in keys {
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
        Ok(())
    }

    /// 模型の鍵 `key` のハンドルで範囲 `asked` に錠を掛け、掛けたかを返す。排他は何の錠とも重ならず、共有は読める所に掛かる。
    fn lock(model: &mut BTreeMap<FileKey, Model>, key: FileKey, asked: (u64, u64), exclusive: bool) -> bool {
        let free = model.get(&key).filter(|file| file.handles > 0).is_some_and(|file| {
            if exclusive { met(model, file.path, None, asked).is_empty() } else { !barred(model, file.path, Some(key), asked, Usage::Read) }
        });
        if let Some(file) = model.get_mut(&key).filter(|_| free) {
            file.locks.push((asked, exclusive));
        }
        free
    }

    /// 模型の鍵 `key` のハンドルの、範囲 `asked` と同じ錠を (排他のものから) 一つ外し、外したかを返す。
    fn unlock(model: &mut BTreeMap<FileKey, Model>, key: FileKey, asked: (u64, u64)) -> bool {
        let Some(file) = model.get_mut(&key).filter(|file| file.handles > 0) else { return false };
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
                    let expected = model.get(&key).filter(|file| file.handles > 0).is_some_and(|file| barred(model, file.path, Some(key), asked, usage));
                    prop_assert_eq!(files.barred(key, span, usage), expected);
                }
            }
        }
        Ok(())
    }

    /// 移す先を開いたものが無く、同じ名前でもなければ、記憶域でファイル (`Ok`) かディレクトリ (`Err`) を移したことを表と模型へ伝える。
    fn moved(files: &mut Files, (model, lengths, stamped): (&mut BTreeMap<FileKey, Model>, &mut BTreeMap<usize, u64>, &mut Stamped), pair: Result<(usize, usize), (usize, usize)>, over: bool, now: u64) {
        let (from, to) = match pair {
            Ok((from, to)) => (*PATHS.get(from).unwrap(), *PATHS.get(to).unwrap()),
            Err((from, to)) => (*DIRS.get(from).unwrap(), *DIRS.get(to).unwrap()),
        };
        let target = PATHS.iter().position(|other| *other == to);
        if target.is_some_and(|target| model.values().any(|file| file.path == target)) || from == to {
            return;
        }
        files.renamed(&named(from), &named(to), over, now);
        if let Some(target) = target {
            lengths.remove(&target);
        }
        for file in model.values_mut() {
            file.path = rebased(file.path, from, to);
        }
        *lengths = core::mem::take(lengths).into_iter().map(|(at, len)| (rebased(at, from, to), len)).collect();
        stamped.moved(from, to, over, now);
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
            let mut time = 0u64;
            let mut tick = |passed: u64| {
                time = time.saturating_add(passed);
                time
            };
            for op in ops {
                match op {
                    Op::Insert { path: at, read, write, share: (share_read, share_write, share_delete), len } => {
                        let share = Share { read: share_read, write: share_write, delete: share_delete };
                        prop_assert_eq!(files.conflicts(&path(at), read, write, share), conflicts(&model, at, read, write, share));
                        token = token.wrapping_add(1);
                        let key = files.insert(FileToken(token), path(at), read, write, share, len);
                        prop_assert!(!model.contains_key(&key), "鍵は開いている間一意");
                        model.insert(key, Model { token: FileToken(token), path: at, read, write, share, position: 0, handles: 1, in_flight: 0, wrote: false, grew: false, locks: Vec::new() });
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
                        let wrote = wrote.map(&mut tick);
                        files.end(key, advance, wrote, &mut storage);
                        if let Some(file) = model.get_mut(&key) {
                            file.in_flight = file.in_flight.saturating_sub(1);
                            file.position = file.position.saturating_add(advance);
                            if let Some(now) = wrote.filter(|_| advance > 0) {
                                file.wrote = true;
                                let len = lengths.get_mut(&file.path).unwrap();
                                file.grew |= file.position > *len;
                                *len = (*len).max(file.position);
                                stamped.wrote(PATHS.get(file.path).unwrap(), now);
                            }
                            sweep(&mut model, &mut lengths, &mut closes, key);
                        }
                    },
                    Op::FinishReading(at, read) => if let Some(&key) = keys.get(at) && model.get(&key).is_some_and(|file| !file.wrote) {
                        files.finish_reading(key, read, &mut storage);
                        if let Some(file) = model.get_mut(&key) {
                            file.in_flight = file.in_flight.saturating_sub(1);
                            file.position = file.position.saturating_add(read);
                            file.handles = 0;
                        }
                        sweep(&mut model, &mut lengths, &mut closes, key);
                    },
                    Op::Close(at) => if let Some(&key) = keys.get(at) {
                        // 書いたハンドルを閉じると、書いたことを一度だけ伝える。
                        let expected = model.get(&key).filter(|file| file.handles <= 1 && file.wrote).map(|file| Written { path: path(file.path), sized: file.grew, archived: false });
                        prop_assert_eq!(files.close(key, &mut storage), expected);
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
                        close_all(&mut model, &mut lengths, &mut closes);
                    }
                    Op::Moved { pair, over, now } => {
                        let now = tick(now);
                        moved(&mut files, (&mut model, &mut lengths, &mut stamped), pair, over, now);
                    }
                    Op::Resize(at, len, now) => if let Some(&key) = keys.get(at) {
                        let now = tick(now);
                        // 長さを変えるとすぐ伝わり、前に書いた分もここで伝わる。
                        let expected = model.get_mut(&key).map(|file| {
                            let before = lengths.insert(file.path, len).unwrap();
                            let sized = file.grew || before != len;
                            (file.wrote, file.grew) = (false, false);
                            stamped.wrote(PATHS.get(file.path).unwrap(), now);
                            Written { path: path(file.path), sized, archived: false }
                        });
                        prop_assert_eq!(files.resize(key, len, now), expected);
                    },
                    Op::Stamp(at, op) => stamp_step(&mut files, &mut stamped, &mut tick, at, op)?,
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
                same_tables(&files, &model, &lengths, &keys)?;
                locks_follow(&files, &model, &keys)?;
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
            files.end(key, by, None, &mut storage);
            prop_assert_eq!(files.get(key).map(sake::svc::files::OpenFile::position), Some(start.saturating_add(by)));
        }

        /// ファイルの時刻は、初めの一度だけ壁時計を読み、その後は実行の時刻の進みを 100 ナノ秒の単位で足す。
        #[test]
        fn the_file_clock_reads_the_wall_once(wall in 0..1u64 << 62, times in prop::collection::vec(0..1u64 << 60, 1..8)) {
            let mut files = Files::default();
            let mut reads = 0u32;
            let first = times[0] / 100;
            for time in &times {
                let shown = files.stamps().clock(Instant::from_nanos(*time), || {
                    reads = reads.saturating_add(1);
                    wall
                });
                prop_assert_eq!(shown, wall.wrapping_sub(first).wrapping_add(time / 100));
            }
            prop_assert_eq!(reads, 1);
        }
    }
}
