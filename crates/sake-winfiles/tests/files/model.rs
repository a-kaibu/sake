//! 表の模型、ホストの記録、操作の生成。

use super::*;

/// 記憶域に頼んだこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    Closed(FileToken),
    Removed(HostPath),
}

/// 閉じたファイルと消したファイルを順に覚えるだけの記憶域。名前が b のファイルは消すのを断る。
#[derive(Default)]
pub(super) struct Closes(pub(super) Vec<Asked>);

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
pub(super) struct Model {
    pub(super) token: FileToken,
    pub(super) path: usize,
    pub(super) opening: Opening,
    pub(super) position: u64,
    pub(super) handles: u32,
    pub(super) in_flight: u32,
    /// 掛けた錠の始まりと長さと、排他か (掛けた順)。
    pub(super) locks: Vec<((u64, u64), bool)>,
    /// 前に伝えた後で、このハンドルが 1 バイト以上書いたか。
    pub(super) wrote: bool,
    /// 前に伝えた後で、このハンドルの書き込みがファイルを伸ばしたか。
    pub(super) grew: bool,
    /// このハンドルで書いても動かない、触れた時刻と書いた時刻か。
    pub(super) pinned: [bool; 2],
}

#[derive(Clone, Debug)]
pub(super) enum Op {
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
pub(super) enum StampOp {
    Asked(u64),
    Born(u64),
    BornDirectory(u64),
    Copied { from: usize, over: bool, now: u64 },
    Removed(u64),
    RemovedDirectory(u64),
}

/// 前の操作からの時間: 短いものと、空いた名前を忘れる 15 秒の前後。
pub(super) fn clock() -> impl Strategy<Value = u64> {
    prop_oneof![4 => 0u64..1000, 1 => 149_999_500u64..150_000_500]
}

/// 小さな範囲 (長さ 0 も、64 ビットの終わりに着くものも)。
pub(super) fn span() -> impl Strategy<Value = (u64, u64)> {
    (prop_oneof![9 => 0u64..8, 1 => (u64::MAX - 3)..(u64::MAX - 2)], 0u64..4)
}

/// 二つの範囲がぶつかるか: 共有するバイトがあるか、長さ 0 のものが相手の二つのバイトの間にある。
pub(super) fn overlap((a, a_len): (u64, u64), (b, b_len): (u64, u64)) -> bool {
    let covers = |start: u64, len: u64, at: u64| (0..len).any(|by| start.checked_add(by) == Some(at));
    match (a_len, b_len) {
        (0, 0) => false,
        (0, _) => a > b && covers(b, b_len, a),
        (_, 0) => b > a && covers(a, a_len, b),
        _ => (0..a_len).any(|by| a.checked_add(by).is_some_and(|at| covers(b, b_len, at))),
    }
}

/// 道筋 `at` のファイルの範囲 `asked` とぶつかる錠を、掛けたのが鍵 `key` のハンドルかと、排他かで並べる。
pub(super) fn met(model: &BTreeMap<FileKey, Model>, at: usize, key: Option<FileKey>, asked: (u64, u64)) -> Vec<(bool, bool)> {
    let held = model.iter().filter(|(_, file)| file.handles > 0 && file.path == at);
    held.flat_map(|(owner, file)| file.locks.iter().filter(|(lock, _)| overlap(*lock, asked)).map(move |(_, exclusive)| (Some(*owner) == key, *exclusive))).collect()
}

/// 錠とぶつかる範囲を鍵 `key` のハンドルで使えないか: 読めるのは他人の排他の錠が無いとき、書けるのは自分の排他の錠だけのとき。
pub(super) fn barred(model: &BTreeMap<FileKey, Model>, at: usize, key: Option<FileKey>, asked: (u64, u64), usage: Usage) -> bool {
    met(model, at, key, asked).contains(&(false, true)) || (usage == Usage::Write && met(model, at, key, asked).iter().any(|(_, exclusive)| !exclusive))
}

/// 一つの時刻への求め。
pub(super) fn wish() -> impl Strategy<Value = Wish> {
    prop_oneof![Just(Wish::Leave), Just(Wish::Pin), (1u64..1000).prop_map(Wish::Set)]
}

/// 開き方。半分ほどは互いに許し合う共有にして、同じファイルに並ぶものを多くする。
pub(super) fn opening() -> impl Strategy<Value = Opening> {
    let share = prop_oneof![Just(Share::ALL), any::<(bool, bool, bool)>().prop_map(|(read, write, delete)| Share { read, write, delete })];
    (any::<(bool, bool, bool, bool)>(), share, any::<bool>()).prop_map(|((read, write, delete, attributes), share, vanishes)| {
        Opening { access: Access { read, write, delete: delete || vanishes, attributes, security: SecurityRights::NONE }, share, vanishes }
    })
}

pub(super) fn op() -> impl Strategy<Value = Op> {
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
pub(super) const PATHS: [&[&str]; 6] = [&["a"], &["b"], &["d", "a"], &["d", "b"], &["e", "a"], &["e", "b"]];
/// ディレクトリの道筋。
pub(super) const DIRS: [&[&str]; 2] = [&["d"], &["e"]];

pub(super) fn named(parts: &[&str]) -> FoldedPath {
    HostPath::new(parts.iter().map(|part| sake_text::Wtf8::from(*part)).collect()).folded()
}

pub(super) fn path(index: usize) -> FoldedPath {
    named(PATHS.get(index).unwrap())
}

/// 道筋 `at` を、`from` の下なら `to` の下へ付け替えた道筋の番号。
pub(super) fn rebased(at: usize, from: &[&str], to: &[&str]) -> usize {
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
pub(super) fn allows(share: Share, access: Access) -> bool {
    (!access.read || share.read) && (!access.write || share.write) && (!access.delete || share.delete)
}

/// 開けない訳: 消えるのを待つファイルか、ゲストが閉じていない同じ道筋のファイルのどれかと、互いのアクセスを互いの共有が許し合わないとき。
/// 属性だけの開き方は共有を比べない。
pub(super) fn obstacle(model: &BTreeMap<FileKey, Model>, vanishing: &BTreeSet<usize>, at: usize, opening: Opening) -> Option<Obstacle> {
    let touches = |access: Access| access.read || access.write || access.delete;
    if vanishing.contains(&at) {
        return Some(Obstacle::Vanishing);
    }
    let mut held = model.values().filter(|file| file.handles > 0 && file.path == at && touches(file.opening.access));
    let free = !touches(opening.access) || held.all(|file| allows(file.opening.share, opening.access) && allows(opening.share, file.opening.access));
    (!free).then_some(Obstacle::Sharing)
}

/// 模型の鍵 `key` のハンドルを一つ閉じる (表の外の後始末は [`sweep`])。閉じて消えるファイルの道筋を返す。
pub(super) fn close(model: &mut BTreeMap<FileKey, Model>, vanishing: &mut BTreeSet<usize>, key: FileKey) -> Option<usize> {
    let file = model.get_mut(&key).filter(|file| file.handles > 0)?;
    file.handles = file.handles.saturating_sub(1);
    let at = file.path;
    if file.handles == 0 && file.opening.vanishes {
        vanishing.insert(at);
    }
    (!model.values().any(|other| other.handles > 0 && other.path == at) && vanishing.remove(&at)).then_some(at)
}

/// 記憶域から `gone` のファイルを消したことを控え、消えたなら道筋を返す (名前が b のファイルは記憶域が断る)。
pub(super) fn erase(asked: &mut Vec<Asked>, gone: Option<usize>) -> Option<FoldedPath> {
    gone.map(path).filter(|gone| {
        asked.push(Asked::Removed(gone.clone().into_path()));
        *gone != named(&["b"])
    })
}

/// 閉じられて要求も無ければ、表から外してホストでも閉じる。同じ道筋が他に無ければ長さも忘れる。
pub(super) fn sweep(model: &mut BTreeMap<FileKey, Model>, lengths: &mut BTreeMap<usize, u64>, closes: &mut Vec<Asked>, key: FileKey) {
    if let Some(file) = model.get(&key).filter(|file| file.handles == 0 && file.in_flight == 0).cloned() {
        model.remove(&key);
        closes.push(Asked::Closed(file.token));
        if !model.values().any(|other| other.path == file.path) {
            lengths.remove(&file.path);
        }
    }
}
