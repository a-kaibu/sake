//! 開いているファイルの表 (`svc::files::Files`) を、鍵から開いたファイルへの写像と道筋ごとの長さの模型と
//! 比べる。開く・位置を変える・要求を始める・終える・長さを変える・閉じる・全て閉じるの任意の並びで、伝える変化、共有の衝突、
//! 位置、長さ、ホストでファイルを閉じる時と順が模型と同じである。

#[cfg(test)]
#[path = "common/stamped.rs"]
mod stamped;

#[cfg(test)]
mod files {
    use sake_ordered::{BTreeMap, BTreeSet};

    use kome::{Instant, IoId};
    use proptest::prelude::*;
    use sake_host::{FileIdentity, Change, FileToken, Finished, FoldedPath, HostPath, Listed, OpenHow, Opened, Ready, Relocation, Namespace, Transfers, StorageError, Ticket, Transfer};
    use sake_winfiles::files::{SecurityRights, Access, Closing, FileKey, Files, Hold, Obstacle, Opening, Share, Span, Usage, Written};
    use sake_winfiles::attributes::{Attributes, Marks};
    use sake_winfiles::stamps::{Entry, Wish, Wishes};

    use super::stamped::Stamped;

    /// 記憶域に頼んだこと。
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Asked {
        Closed(FileToken),
        Removed(HostPath),
    }

    /// 閉じたファイルと消したファイルを順に覚えるだけの記憶域。名前が b のファイルは消すのを断る。
    #[derive(Default)]
    struct Closes(Vec<Asked>);

    impl Namespace for Closes {
        fn open(&mut self, _: &HostPath, _: OpenHow) -> Result<Opened, StorageError> {
            Err(StorageError::NotFound)
        }
        fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
            assert_eq!(change, Change::RemoveFile);
            self.0.push(Asked::Removed(path.clone()));
            if *path == named(&["b"]).into_path() { Err(StorageError::AccessDenied) } else { Ok(()) }
        }
        fn relocate(&mut self, _: &HostPath, _: &HostPath, _: Relocation) -> Result<u64, StorageError> {
            Err(StorageError::NotFound)
        }
        fn link(&mut self, _: &HostPath, _: &HostPath) -> Result<(), StorageError> {
            Err(StorageError::NotFound)
        }
        fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
            // 名前が a と b の二つは、前の実行で作られた同じファイルのリンク。
            let removed = self.0.contains(&Asked::Removed(path.clone()));
            if !removed && (*path == named(&["a"]).into_path() || *path == named(&["b"]).into_path()) {
                Ok(Some(FileIdentity { node: 1, links: 2 }))
            } else {
                Err(StorageError::NotFound)
            }
        }
        fn list(&mut self, _: &HostPath) -> Result<Vec<Listed>, StorageError> {
            Err(StorageError::NotFound)
        }
        fn close(&mut self, file: FileToken) {
            self.0.push(Asked::Closed(file));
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
        opening: Opening,
        position: u64,
        handles: u32,
        in_flight: u32,
        /// 掛けた錠の始まりと長さと、排他か (掛けた順)。
        locks: Vec<((u64, u64), bool)>,
        /// 前に伝えた後で、このハンドルが 1 バイト以上書いたか。
        wrote: bool,
        /// 前に伝えた後で、このハンドルの書き込みがファイルを伸ばしたか。
        grew: bool,
        /// このハンドルで書いても動かない、触れた時刻と書いた時刻か。
        pinned: [bool; 2],
    }

    #[derive(Clone, Debug)]
    enum Op {
        Insert { path: usize, opening: Opening, len: u64 },
        Seek(usize, u64),
        Begin(usize),
        End { at: usize, advance: u64, wrote: Option<u64> },
        FinishReading(usize, u64),
        Close(usize),
        Duplicate(usize),
        Exit,
        CloseAll,
        /// 記憶域でファイル (`Ok`) かディレクトリ (`Err`、d と e) を移した。
        Moved { pair: Result<(usize, usize), (usize, usize)>, over: bool, now: u64 },
        Replaced(usize, u64),
        /// 時刻と番号の操作。
        Stamp(usize, StampOp),
        /// 閉じていないファイルの長さを時刻つきで変えた。
        Resize(usize, u64, u64),
        /// 閉じていないファイルの作った・触れた・書いた時刻を時刻つきで決めた。
        SetTimes(usize, [Wish; 3], u64),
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

    /// 一つの時刻への求め。
    fn wish() -> impl Strategy<Value = Wish> {
        prop_oneof![Just(Wish::Leave), Just(Wish::Pin), (1u64..1000).prop_map(Wish::Set)]
    }

    /// 開き方。半分ほどは互いに許し合う共有にして、同じファイルに並ぶものを多くする。
    fn opening() -> impl Strategy<Value = Opening> {
        let share = prop_oneof![Just(Share::ALL), any::<(bool, bool, bool)>().prop_map(|(read, write, delete)| Share { read, write, delete })];
        (any::<(bool, bool, bool, bool)>(), share, any::<bool>()).prop_map(|((read, write, delete, attributes), share, vanishes)| {
            Opening { access: Access { read, write, delete: delete || vanishes, attributes, security: SecurityRights::NONE }, share, vanishes }
        })
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            4 => (0usize..PATHS.len(), opening(), 0u64..64).prop_map(|(path, opening, len)| Op::Insert { path, opening, len }),
            2 => (0usize..8, 0u64..128).prop_map(|(at, position)| Op::Seek(at, position)),
            3 => (0usize..8).prop_map(Op::Begin),
            3 => (0usize..8, 0u64..32, proptest::option::of(clock())).prop_map(|(at, advance, wrote)| Op::End { at, advance, wrote }),
            1 => (0usize..8, 0u64..32).prop_map(|(at, read)| Op::FinishReading(at, read)),
            3 => (0usize..8).prop_map(Op::Close),
            2 => (0usize..8).prop_map(Op::Duplicate),
            1 => Just(Op::Exit),
            1 => Just(Op::CloseAll),
            2 => (0usize..PATHS.len(), 0usize..PATHS.len(), any::<bool>(), clock()).prop_map(|(from, to, over, now)| Op::Moved { pair: Ok((from, to)), over, now }),
            1 => (0usize..DIRS.len(), 0usize..DIRS.len(), clock()).prop_map(|(from, to, now)| Op::Moved { pair: Err((from, to)), over: false, now }),
            1 => (0usize..PATHS.len(), 0u64..64).prop_map(|(at, len)| Op::Replaced(at, len)),
            1 => (0usize..8, 0u64..64, clock()).prop_map(|(at, len, now)| Op::Resize(at, len, now)),
            2 => (0usize..8, [wish(), wish(), wish()], clock()).prop_map(|(at, wishes, now)| Op::SetTimes(at, wishes, now)),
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
        HostPath::new(parts.iter().map(|part| sake_text::Wtf8::from(*part)).collect()).folded()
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

    /// `share` が `access` の読み・書き・消すを全て許すか。
    fn allows(share: Share, access: Access) -> bool {
        (!access.read || share.read) && (!access.write || share.write) && (!access.delete || share.delete)
    }

    /// 開けない訳: 消えるのを待つファイルか、ゲストが閉じていない同じ道筋のファイルのどれかと、互いのアクセスを互いの共有が許し合わないとき。
    /// 属性だけの開き方は共有を比べない。
    fn obstacle(model: &BTreeMap<FileKey, Model>, vanishing: &BTreeSet<usize>, at: usize, opening: Opening) -> Option<Obstacle> {
        let touches = |access: Access| access.read || access.write || access.delete;
        if vanishing.contains(&at) {
            return Some(Obstacle::Vanishing);
        }
        let mut held = model.values().filter(|file| file.handles > 0 && file.path == at && touches(file.opening.access));
        let free = !touches(opening.access) || held.all(|file| allows(file.opening.share, opening.access) && allows(opening.share, file.opening.access));
        (!free).then_some(Obstacle::Sharing)
    }

    /// 模型の鍵 `key` のハンドルを一つ閉じる (表の外の後始末は [`sweep`])。閉じて消えるファイルの道筋を返す。
    fn close(model: &mut BTreeMap<FileKey, Model>, vanishing: &mut BTreeSet<usize>, key: FileKey) -> Option<usize> {
        let file = model.get_mut(&key).filter(|file| file.handles > 0)?;
        file.handles = file.handles.saturating_sub(1);
        let at = file.path;
        if file.handles == 0 && file.opening.vanishes {
            vanishing.insert(at);
        }
        (!model.values().any(|other| other.handles > 0 && other.path == at) && vanishing.remove(&at)).then_some(at)
    }

    /// 記憶域から `gone` のファイルを消したことを控え、消えたなら道筋を返す (名前が b のファイルは記憶域が断る)。
    fn erase(asked: &mut Vec<Asked>, gone: Option<usize>) -> Option<FoldedPath> {
        gone.map(path).filter(|gone| {
            asked.push(Asked::Removed(gone.clone().into_path()));
            *gone != named(&["b"])
        })
    }

    /// 閉じられて要求も無ければ、表から外してホストでも閉じる。同じ道筋が他に無ければ長さも忘れる。
    fn sweep(model: &mut BTreeMap<FileKey, Model>, lengths: &mut BTreeMap<usize, u64>, closes: &mut Vec<Asked>, key: FileKey) {
        if let Some(file) = model.get(&key).filter(|file| file.handles == 0 && file.in_flight == 0).cloned() {
            model.remove(&key);
            closes.push(Asked::Closed(file.token));
            if !model.values().any(|other| other.path == file.path) {
                lengths.remove(&file.path);
            }
        }
    }

    /// 開いたファイル `key` の時刻を、表と手本の両方で決める。
    fn set_times(files: &mut Files, (model, stamped): (&mut BTreeMap<FileKey, Model>, &mut Stamped), key: FileKey, wishes: [Wish; 3], now: u64) {
        let [created, accessed, written] = wishes;
        files.set_times(key, Wishes { created, accessed, written }, now);
        if let Some(file) = model.get_mut(&key) {
            for (pinned, wish) in file.pinned.iter_mut().zip([accessed, written]) {
                *pinned |= wish != Wish::Leave;
            }
            stamped.wish(PATHS.get(file.path).unwrap(), now, wishes);
        }
    }

    /// 手本で開いたファイル `key` の長さを変えて、伝わる変化を返す。長さを変えるとすぐ伝わり、前に書いた分もここで伝わる。
    fn resized((model, lengths, stamped): (&mut BTreeMap<FileKey, Model>, &mut BTreeMap<usize, u64>, &mut Stamped), key: FileKey, len: u64, now: u64) -> Option<Written> {
        let file = model.get_mut(&key)?;
        let before = lengths.insert(file.path, len).unwrap();
        let sized = file.grew || before != len;
        (file.wrote, file.grew) = (false, false);
        stamped.wrote(PATHS.get(file.path).unwrap(), now, file.pinned);
        Some(Written { path: path(file.path), sized, archived: false })
    }

    /// 時刻の操作 `op` を道筋 `at` に、表と手本の両方へ行い、答えを比べる。
    fn stamp_step(files: &mut Files, stamped: &mut Stamped, tick: &mut impl FnMut(u64) -> u64, at: usize, op: StampOp) -> Result<(), TestCaseError> {
        let parts = *PATHS.get(at).unwrap();
        match op {
            StampOp::Asked(now) => {
                let now = tick(now);
                let stamp = files.stamp(&path(at), now);
                prop_assert_eq!((stamp.created, stamp.accessed, stamp.written, stamp.number), stamped.of(parts, now));
            }
            StampOp::Born(now) => {
                let now = tick(now);
                let stamp = files.born(path(at), Entry::File, now);
                prop_assert_eq!((stamp.created, stamp.accessed, stamp.written, stamp.number), stamped.born(parts, true, now));
            }
            StampOp::BornDirectory(now) => {
                let now = tick(now);
                let stamp = files.born(path(at), Entry::Directory, now);
                prop_assert_eq!((stamp.created, stamp.accessed, stamp.written, stamp.number), stamped.born(parts, false, now));
            }
            StampOp::Copied { from, over, now } => {
                let now = tick(now);
                files.wrote_copy(&path(from), &path(at), over, now);
                let (_, _, written, _) = stamped.of(PATHS.get(from).unwrap(), now);
                let (created, _, _, number) = if over { stamped.of(parts, now) } else { stamped.born(parts, true, now) };
                stamped.known.insert(parts.to_vec(), (created, now, written, number));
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

    /// 鍵 `key` のハンドルを、表と模型の両方で一つ閉じ、伝える変化を比べる。消えるのを転送が待たせるなら、そう答えることだけを確かめる。
    fn close_step(files: &mut Files, storage: &mut Closes, (model, vanishing, lengths, closes): (&mut BTreeMap<FileKey, Model>, &mut BTreeSet<usize>, &mut BTreeMap<usize, u64>, &mut Vec<Asked>), key: FileKey) -> Result<(), TestCaseError> {
        let before = model.get(&key).cloned();
        let mut after = (model.clone(), vanishing.clone());
        let gone = close(&mut after.0, &mut after.1, key);
        let busy = gone.is_some_and(|gone| model.values().any(|file| file.path == gone && file.in_flight > 0));
        prop_assert_eq!(files.vanishes_busy(key), busy);
        if busy {
            return Ok(());
        }
        (*model, *vanishing) = after;
        sweep(model, lengths, closes, key);
        // 書いたハンドルを閉じると、書いたことを一度だけ伝える。
        let written = before.filter(|file| file.handles <= 1 && file.wrote).map(|file| Written { path: path(file.path), sized: file.grew, archived: false });
        let removed = erase(closes, gone);
        prop_assert_eq!(files.close(key, storage), Closing { written, removed });
        Ok(())
    }

    /// 表のファイル・共有・長さが手本と同じ。
    fn same_tables(files: &Files, model: &BTreeMap<FileKey, Model>, vanishing: &BTreeSet<usize>, lengths: &BTreeMap<usize, u64>, keys: &[FileKey]) -> Result<(), TestCaseError> {
        prop_assert_eq!(files.len(), model.len());
        prop_assert_eq!(files.is_empty(), model.is_empty());
        let held: Vec<_> = files.all_held().map(|held| (held.token, held.path, held.write)).collect();
        prop_assert_eq!(held, model.values().map(|file| (file.token.0, path(file.path), file.opening.access.write)).collect::<Vec<_>>());
        for (dir, parts) in DIRS.iter().enumerate() {
            let below = model.values().any(|file| file.handles > 0 && PATHS.get(file.path).unwrap().starts_with(parts));
            prop_assert_eq!(files.held_below(&named(parts)), below, "{}", dir);
        }
        for at in 0..PATHS.len() {
            prop_assert_eq!(files.in_table(&path(at)), model.values().any(|file| file.path == at));
            prop_assert_eq!(files.held_at(&path(at)), model.values().any(|file| file.handles > 0 && file.path == at));
            prop_assert_eq!(files.vanishing(&path(at).into_path()), vanishing.contains(&at));
        }
        for &key in keys {
            let held = model.get(&key).filter(|file| file.handles > 0);
            let got = files.get(key);
            prop_assert_eq!(got.is_some(), held.is_some());
            if let (Some(got), Some(file)) = (got, held) {
                prop_assert_eq!(got.token(), file.token);
                prop_assert_eq!(got.readable(), file.opening.access.read);
                prop_assert_eq!(got.writable(), file.opening.access.write);
                prop_assert_eq!(got.stampable(), file.opening.access.attributes);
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
    fn close_all(model: &mut BTreeMap<FileKey, Model>, lengths: &mut BTreeMap<usize, u64>, closes: &mut Vec<Asked>) {
        closes.extend(core::mem::take(model).into_values().map(|file| Asked::Closed(file.token)));
        lengths.clear();
    }

    /// 模型のプロセスが終わる: 全て閉じてから、消えるファイルを道筋の順に消し、消えた道筋を返す。
    fn exit(model: &mut BTreeMap<FileKey, Model>, vanishing: &mut BTreeSet<usize>, lengths: &mut BTreeMap<usize, u64>, closes: &mut Vec<Asked>) -> Vec<FoldedPath> {
        vanishing.extend(model.values().filter(|file| file.handles > 0 && file.opening.vanishes).map(|file| file.path));
        close_all(model, lengths, closes);
        core::mem::take(vanishing).into_iter().filter_map(|gone| erase(closes, Some(gone))).collect()
    }

    /// どの道筋とどの鍵についても、いくつかの範囲を錠が拒むかが模型と同じ。
    fn locks_follow(files: &Files, model: &BTreeMap<FileKey, Model>, keys: &[FileKey]) -> Result<(), TestCaseError> {
        for asked in [(0, 2), (1, 1), (2, 0), (3, 9), (u64::MAX, 1)] {
            let span = Span::new(sake_geom::Span { start: asked.0, len: asked.1 }).unwrap();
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
    fn moved(files: &mut Files, (model, vanishing, lengths, stamped): (&mut BTreeMap<FileKey, Model>, &mut BTreeSet<usize>, &mut BTreeMap<usize, u64>, &mut Stamped), pair: Result<(usize, usize), (usize, usize)>, over: bool, now: u64) {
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
        *vanishing = core::mem::take(vanishing).into_iter().map(|at| rebased(at, from, to)).collect();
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
            let mut vanishing: BTreeSet<usize> = BTreeSet::new();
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
                    Op::Insert { path: at, opening, len } => {
                        prop_assert_eq!(files.obstacle(&path(at), opening, &mut storage), obstacle(&model, &vanishing, at, opening));
                        // リンクが無ければ、名前は中身と同じ訳で消せない。
                        prop_assert_eq!(files.name_obstacle(&path(at), opening), obstacle(&model, &vanishing, at, opening));
                        token = token.wrapping_add(1);
                        let key = files.insert(FileToken(token), path(at), opening, len);
                        prop_assert!(!model.contains_key(&key), "鍵は開いている間一意");
                        model.insert(key, Model { token: FileToken(token), path: at, opening, position: 0, handles: 1, in_flight: 0, wrote: false, grew: false, pinned: [false; 2], locks: Vec::new() });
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
                                stamped.wrote(PATHS.get(file.path).unwrap(), now, file.pinned);
                            }
                            sweep(&mut model, &mut lengths, &mut closes, key);
                        }
                    },
                    Op::FinishReading(at, read) => if let Some(&key) = keys.get(at) && model.get(&key).is_some_and(|file| !file.wrote && !file.opening.vanishes && !vanishing.contains(&file.path)) {
                        files.finish_reading(key, read, &mut storage);
                        if let Some(file) = model.get_mut(&key) {
                            file.in_flight = file.in_flight.saturating_sub(1);
                            file.position = file.position.saturating_add(read);
                            file.handles = 0;
                        }
                        sweep(&mut model, &mut lengths, &mut closes, key);
                    },
                    Op::Close(at) => if let Some(&key) = keys.get(at) {
                        close_step(&mut files, &mut storage, (&mut model, &mut vanishing, &mut lengths, &mut closes), key)?;
                    },
                    Op::Duplicate(at) => if let Some(&key) = keys.get(at) {
                        files.duplicated(key);
                        if let Some(file) = model.get_mut(&key).filter(|file| file.handles > 0) {
                            file.handles = file.handles.saturating_add(1);
                        }
                    },
                    Op::Exit => {
                        let removed = files.exit(&mut storage);
                        let gone = exit(&mut model, &mut vanishing, &mut lengths, &mut closes);
                        prop_assert_eq!(removed, gone);
                    }
                    Op::CloseAll => {
                        files.close_all(&mut storage);
                        close_all(&mut model, &mut lengths, &mut closes);
                        vanishing.clear();
                    }
                    Op::Moved { pair, over, now } => {
                        let now = tick(now);
                        moved(&mut files, (&mut model, &mut vanishing, &mut lengths, &mut stamped), pair, over, now);
                    }
                    Op::Resize(at, len, now) => if let Some(&key) = keys.get(at) {
                        let now = tick(now);
                        prop_assert_eq!(files.resize(key, sake_winfiles::files::Length { len, now }), resized((&mut model, &mut lengths, &mut stamped), key, len, now));
                    },
                    Op::SetTimes(at, wishes, now) => if let Some(&key) = keys.get(at) {
                        set_times(&mut files, (&mut model, &mut stamped), key, wishes, tick(now));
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
                        prop_assert_eq!(files.lock(key, Span::new(sake_geom::Span { start: asked.0, len: asked.1 }).unwrap(), hold), lock(&mut model, key, asked, exclusive));
                    },
                    Op::Unlock(at, asked) => if let Some(&key) = keys.get(at) {
                        prop_assert_eq!(files.unlock(key, Span::new(sake_geom::Span { start: asked.0, len: asked.1 }).unwrap()), unlock(&mut model, key, asked));
                    },
                }
                prop_assert_eq!(&storage.0, &closes);
                same_tables(&files, &model, &vanishing, &lengths, &keys)?;
                locks_follow(&files, &model, &keys)?;
            }
        }

        #[test]
        fn closing_everything_drops_the_locks(start in any::<u64>(), len in any::<u64>()) {
            let mut files = Files::default();
            let opening = Opening { access: Access { read: true, ..Access::WRITE }, share: Share { read: true, write: true, delete: false }, vanishes: false };
            let key = files.insert(FileToken(1), path(0), opening, 0);
            if let Some(span) = Span::new(sake_geom::Span { start, len }) {
                prop_assert!(files.lock(key, span, Hold::Exclusive));
                files.close_all(&mut Closes::default());
                prop_assert!(!files.unlock(key, span));
                let again = files.insert(FileToken(2), path(0), opening, 0);
                prop_assert!(files.lock(again, span, Hold::Exclusive));
            }
        }

        #[test]
        fn advancing_saturates(start in any::<u64>(), by in any::<u64>()) {
            let mut files = Files::default();
            let key = files.insert(FileToken(1), path(0), Opening { access: Access::READ, share: Share::ALL, vanishes: false }, 0);
            files.seek(key, start);
            let mut storage = Closes::default();
            files.begin(key);
            files.end(key, by, None, &mut storage);
            prop_assert_eq!(files.get(key).map(sake_winfiles::files::OpenFile::position), Some(start.saturating_add(by)));
        }

        /// ファイルの時刻は、初めの一度だけ壁時計を読み、その後は実行の時刻の進みを 100 ナノ秒の単位で足す。
        #[test]
        fn the_file_clock_reads_the_wall_once(wall in 0..1u64 << 62, times in prop::collection::vec(0..1u64 << 60, 1..8)) {
            let mut files = Files::default();
            let mut reads = 0u32;
            let first = times[0] / 100;
            for time in &times {
                let shown = files.clock(Instant::from_nanos(*time), || {
                    reads = reads.saturating_add(1);
                    wall
                });
                prop_assert_eq!(shown, wall.wrapping_sub(first).wrapping_add(time / 100));
            }
            prop_assert_eq!(reads, 1);
        }
    }

    /// 名前を二つ持つファイルへの操作。`bool` は二つの名前のどちらを使うか。
    #[derive(Clone, Debug)]
    enum Shared {
        Marked(bool, u32),
        Opened(bool, u64),
        Locked(usize, u64, u64, bool),
        Written(usize, u64, u64),
        Timed(usize, u64, u64),
        Closed(usize),
    }

    fn shared() -> impl Strategy<Value = Shared> {
        prop_oneof![
            (any::<bool>(), 0u32..0x40).prop_map(|(other, bits)| Shared::Marked(other, bits)),
            (any::<bool>(), 0u64..64).prop_map(|(other, len)| Shared::Opened(other, len)),
            (0usize..6, 0u64..8, 1u64..8, any::<bool>()).prop_map(|(at, start, len, exclusive)| Shared::Locked(at, start, len, exclusive)),
            (0usize..6, 0u64..32, 1u64..64).prop_map(|(at, done, now)| Shared::Written(at, done, now)),
            (0usize..6, 1u64..64, 1u64..64).prop_map(|(at, written, now)| Shared::Timed(at, written, now)),
            (0usize..6).prop_map(Shared::Closed),
        ]
    }

    /// `op` を、`one` か `two` の名前で行う。開いたファイルの鍵は `keys` に足す。
    fn shared_step(files: &mut Files, keys: &mut Vec<FileKey>, (one, two): (&FoldedPath, &FoldedPath), op: &Shared) {
        let name = |other: bool| if other { two } else { one };
        let key = |at: usize| keys.get(at).copied();
        match *op {
            Shared::Marked(other, bits) => files.mark(name(other).clone(), Marks::File(Attributes::set(bits))),
            Shared::Opened(other, len) => {
                let len = files.known_length(name(other)).unwrap_or(len);
                let opening = Opening { access: Access { read: true, write: true, delete: false, attributes: true, security: SecurityRights::NONE }, share: Share::ALL, vanishes: false };
                keys.push(files.insert(FileToken(0), name(other).clone(), opening, len));
            }
            Shared::Locked(at, start, len, exclusive) => {
                if let Some(key) = key(at) {
                    files.lock(key, Span::new(sake_geom::Span { start, len }).unwrap(), if exclusive { Hold::Exclusive } else { Hold::Shared });
                }
            }
            Shared::Written(at, done, now) => {
                if let Some(key) = key(at) {
                    files.begin(key);
                    files.end_at(key, sake_geom::Span { start: 0, len: done }, Some(now), true, &mut Closes::default());
                }
            }
            Shared::Timed(at, written, now) => {
                if let Some(key) = key(at) {
                    files.set_times(key, Wishes { created: Wish::Leave, accessed: Wish::Leave, written: Wish::Set(written) }, now);
                }
            }
            Shared::Closed(at) => {
                if let Some(key) = key(at) {
                    drop(files.close(key, &mut Closes::default()));
                }
            }
        }
    }

    /// 中身ごとの状態 (属性・長さ・錠・時刻) が、名前 `name` から見て `alone` の名前 `lone` と同じ。
    fn same_content(files: &mut Files, name: &FoldedPath, alone: &mut Files, lone: &FoldedPath) -> Result<(), TestCaseError> {
        prop_assert_eq!(files.marks(name, &mut Closes::default()), alone.marks(lone, &mut Closes::default()));
        prop_assert_eq!(files.known_length(name), alone.known_length(lone));
        for start in 0..16 {
            let span = Span::new(sake_geom::Span { start, len: 1 }).unwrap();
            for usage in [Usage::Read, Usage::Write] {
                prop_assert_eq!(files.locked(name, span, usage), alone.locked(lone, span, usage));
            }
        }
        let (seen, expected) = (files.stamp(name, 100), alone.stamp(lone, 100));
        prop_assert_eq!((seen.created, seen.written), (expected.created, expected.written));
        Ok(())
    }

    proptest! {
        /// リンクした二つの名前への操作は、一つの名前への同じ操作と同じ中身の状態になる。片方の名前を消しても残りに状態が残る。
        #[test]
        fn linked_names_share_one_content(ops in prop::collection::vec(shared(), 0..32), dropped in any::<bool>()) {
            let (one, two) = (named(&["a"]), named(&["b"]));
            let mut files = Files::default();
            let mut alone = Files::default();
            alone.stamp(&one, 0);
            files.link(&one, two.clone(), sake_winfiles::files::Length { len: 0, now: 0 });
            let (mut keys, mut lone_keys) = (Vec::new(), Vec::new());
            for op in &ops {
                shared_step(&mut files, &mut keys, (&one, &two), op);
                shared_step(&mut alone, &mut lone_keys, (&one, &one), op);
                for name in [&one, &two] {
                    same_content(&mut files, name, &mut alone, &one)?;
                }
            }
            let (gone, kept) = if dropped { (&two, &one) } else { (&one, &two) };
            files.removed(gone, Entry::File, 100);
            // 消した名前は、記憶域にも無いと答える。
            let mut storage = Closes(vec![Asked::Removed(gone.clone().into_path())]);
            prop_assert_eq!(files.marks(kept, &mut storage), alone.marks(&one, &mut storage));
            prop_assert_eq!(files.stamp(kept, 100).written, alone.stamp(&one, 100).written);
            prop_assert_eq!(files.marks(gone, &mut storage), None);
            // 残りの名前も消せば、同じ名前で作り直したファイルに状態は残らない。
            files.removed(kept, Entry::File, 100);
            prop_assert_eq!(files.marks(kept, &mut storage), None);
        }

        /// 一覧に出る情報は、その名前で触れたときのもののまま。他の名前で変えても動かない。開いている間は今の情報を出すので無い。
        #[test]
        fn a_listing_shows_what_its_own_name_touched(ops in prop::collection::vec((any::<bool>(), 1u32..8), 0..16)) {
            let names = [named(&["a"]), named(&["b"])];
            let mut files = Files::default();
            let mut storage = Closes::default();
            prop_assert!(files.listed(&names[0]).is_none());
            for name in &names {
                files.linked_file(name, 6, &mut storage);
            }
            let mut last = [None, None];
            for (other, bits) in ops {
                let at = usize::from(other);
                let marks = Marks::File(Attributes::set(bits));
                files.mark(names[at].clone(), marks);
                last[at] = Some(marks);
                for (name, last) in names.iter().zip(last) {
                    let listed = files.listed(name).unwrap();
                    prop_assert_eq!((listed.marks, listed.len), (last, 6));
                }
            }
            let key = files.insert(FileToken(1), names[0].clone(), Opening { access: Access::READ, share: Share::ALL, vanishes: false }, 6);
            prop_assert!(files.listed(&names[0]).is_none());
            drop(files.close(key, &mut storage));
            prop_assert!(files.listed(&names[0]).is_some());
        }
    }

    /// 前の実行で作られたリンクは、片方の名前に状態ができた後で他の名前を開くか聞くと、同じ中身の組になる。
    #[test]
    fn a_link_made_before_the_run_is_found() {
        let (one, two, other) = (named(&["a"]), named(&["b"]), named(&["d", "a"]));
        let mut files = Files::default();
        let mut storage = Closes::default();
        // 組が無ければ記憶域に尋ねず、別の中身のままになる。
        assert_eq!(files.marks(&two, &mut storage), None);
        files.linked_file(&one, 6, &mut storage);
        let marks = Marks::File(Attributes::set(1));
        files.mark(one.clone(), marks);
        assert_eq!(files.marks(&two, &mut storage), Some(marks));
        assert_eq!(files.marks(&other, &mut storage), None);
        let exclusive = Opening { access: Access::READ, share: Share { read: false, write: false, delete: false }, vanishes: false };
        files.insert(FileToken(1), one.clone(), exclusive, 6);
        assert_eq!(files.obstacle(&two, exclusive, &mut storage), Some(Obstacle::Sharing));
        assert_eq!(files.name_obstacle(&two, exclusive), None);
    }
}
