//! プロセスとモジュールの一覧の写し (`CreateToolhelp32Snapshot`) と、その項目のバイト。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

/// TH32CS_SNAPPROCESS
pub const SNAP_PROCESS: u32 = 2;

/// TH32CS_SNAPMODULE
pub const SNAP_MODULE: u32 = 8;

/// TH32CS_INHERIT (子に継がせる印。sake の答えは変わらない)
pub const INHERIT: u32 = 0x8000_0000;

/// PROCESSENTRY32 の szExeFile の長さ (終わりの 0 を含む)。
pub const NAME_LEN: usize = 260;

/// 写しの鍵。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct SnapshotKey(u32);

#[cfg(kani)]
impl SnapshotKey {
    /// 証明で使う任意の鍵。
    pub const fn proof(key: u32) -> SnapshotKey {
        SnapshotKey(key)
    }
}

/// 一覧の一つのプロセス。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Running {
    /// 番号。
    #[save(1)]
    pub id: u32,
    /// スレッドの数。
    #[save(2)]
    pub threads: u32,
    /// 親の番号。
    #[save(3)]
    pub parent: u32,
    /// スレッドの基本の優先度。
    #[save(4)]
    pub priority: u32,
    /// 実行ファイルの名前 (ANSI、終わりの 0 を含めない)。
    #[save(5)]
    pub name: Vec<u8>,
}

/// 一つの写し。
#[derive(Debug, Save)]
struct Snapshot {
    /// 作ったときの一覧。
    #[save(1)]
    processes: Vec<Running>,
    /// 次に返す位置。
    #[save(2)]
    next: usize,
    /// 作ったときのモジュールの一覧 (モジュールを求めない写しは空)。
    #[save(3, absent = Vec::new())]
    modules: Vec<Loaded>,
    /// 次に返すモジュールの位置。
    #[save(4, absent = 0)]
    next_module: usize,
}

/// 開いている写し。
#[derive(Debug, Default, Save)]
pub struct Snapshots {
    /// 鍵から写しへ。
    #[save(1)]
    open: BTreeMap<SnapshotKey, Snapshot>,
    /// 次の鍵の番号。
    #[save(2)]
    next: u32,
}

impl Snapshots {
    /// 一覧の写しを開く。
    ///
    /// # 契約
    /// - 拒む: 鍵の番号が尽きれば `None`
    /// - 後: 新しい鍵の写しは、二つの一覧の始めにいる @test(snapshots_walk_their_own_lists)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 一覧はどの長さでも (しまうだけ)
    #[flux_rs::spec(fn(&mut Self, Vec<Running>, Vec<Loaded>) -> Option<SnapshotKey>)]
    pub fn take(&mut self, processes: Vec<Running>, modules: Vec<Loaded>) -> Option<SnapshotKey> {
        let key = SnapshotKey(self.next);
        self.next = self.next.checked_add(1)?;
        self.open.insert(key, Snapshot { processes, next: 0, modules, next_module: 0 });
        Some(key)
    }

    /// 写し `key` の、最初 (`first`) か次のプロセス。
    ///
    /// # 契約
    /// - 拒む: 開いていない鍵は `None`
    /// - 後: [`step`] の位置のプロセス。終わりなら内側の `None` @test(snapshots_walk_their_own_lists)
    /// - 変える: self.open
    ///
    /// 篩型で絞らない: 位置は写しの中で確かめる
    #[flux_rs::spec(fn(&mut Self, SnapshotKey, bool) -> Option<Option<Running>>)]
    pub fn process(&mut self, key: SnapshotKey, first: bool) -> Option<Option<Running>> {
        let snapshot = self.open.get_mut(&key)?;
        let stepped = step(snapshot.processes.len(), snapshot.next, first);
        snapshot.next = stepped.next;
        Some(stepped.shown.and_then(|at| snapshot.processes.get(at)).cloned())
    }

    /// 写し `key` の、最初 (`first`) か次のモジュール。
    ///
    /// # 契約
    /// - 拒む: 開いていない鍵は `None`
    /// - 後: [`step`] の位置のモジュール。終わりなら内側の `None` @test(snapshots_walk_their_own_lists)
    /// - 変える: self.open
    ///
    /// 篩型で絞らない: 位置は写しの中で確かめる
    #[flux_rs::spec(fn(&mut Self, SnapshotKey, bool) -> Option<Option<Loaded>>)]
    pub fn module(&mut self, key: SnapshotKey, first: bool) -> Option<Option<Loaded>> {
        let snapshot = self.open.get_mut(&key)?;
        let stepped = step(snapshot.modules.len(), snapshot.next_module, first);
        snapshot.next_module = stepped.next;
        Some(stepped.shown.and_then(|at| snapshot.modules.get(at)).cloned())
    }

    /// 閉じた写しを忘れる。
    ///
    /// # 契約
    /// - 後: 鍵の写しは無い @test(sake::guests toolhelp::the_default_host_matches_windows)
    /// - 変える: self.open
    pub fn close(&mut self, key: SnapshotKey) {
        self.open.remove(&key);
    }
}

/// 写しに入れる一覧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contents {
    /// プロセスの一覧。
    pub processes: bool,
    /// モジュールの一覧。
    pub modules: bool,
}

/// 旗 `flags` の求める一覧。
///
/// # 契約
/// - 拒む: TH32CS_SNAPPROCESS・TH32CS_SNAPMODULE・TH32CS_INHERIT の他の印があるか、どちらの一覧も求めなければ `None`
/// - 後: 求める一覧 @kani(toolhelp_flags)
///
/// 篩型で絞らない: 旗はどの値でも (印を見るだけ)
#[must_use]
pub const fn contents(flags: u32) -> Option<Contents> {
    let lists = flags & !INHERIT;
    if lists == 0 || lists & !(SNAP_PROCESS | SNAP_MODULE) != 0 {
        return None;
    }
    Some(Contents { processes: lists & SNAP_PROCESS != 0, modules: lists & SNAP_MODULE != 0 })
}

/// 写しの位置を一つ進めた答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stepped {
    /// 答える項目の位置 (終わりなら `None`)。
    shown: Option<usize>,
    /// 次に返す位置。
    next: usize,
}

/// `count` 個の写しの、次に返す位置が `next` のときの答え。`first` は Process32First。
///
/// # 契約
/// - 後: Process32First は最初の項目、Process32Next は `next` の項目を答え、次はその後。`count` に着いていれば答えは無く、位置は動かない @test(sake::guests toolhelp::the_default_host_matches_windows) @kani(toolhelp_positions)
///
/// 篩型で絞らない: 位置はどの値でも (`count` と比べる)
const fn step(count: usize, next: usize, first: bool) -> Stepped {
    let at = if first { 0 } else { next };
    if at < count { Stepped { shown: Some(at), next: at.saturating_add(1) } } else { Stepped { shown: None, next: at } }
}

/// PROCESSENTRY32 の dwSize の後 (cntUsage から dwFlags までと、終わりの 0 までの名前)。Windows は dwSize と名前の後の
/// バイトに触れない (guest/toolhelp.golden の size.more・kept)。
///
/// # 契約
/// - 後: 使われない欄は 0 で、番号・スレッドの数・親・優先度と、[`NAME_LEN`] に収まる名前と終わりの 0 @test(sake::guests toolhelp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と数はどの値でも (写すだけ)
#[must_use]
pub fn entry_bytes(process: &Running) -> Vec<u8> {
    let mut bytes = word_bytes(&[0, process.id, 0, 0, process.threads, process.parent, process.priority, 0]);
    bytes.extend(process.name.iter().take(NAME_LEN.saturating_sub(1)));
    bytes.push(0);
    bytes
}

/// PROCESSENTRY32W の dwSize の後: ANSI と同じ欄と、0 で埋めた 260 単位の名前 (guest/toolmod.golden の process.*)。
///
/// # 契約
/// - 後: 552 バイト @test(sake::guests toolmod::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と数はどの値でも (写すだけ)
#[must_use]
pub fn wide_entry_bytes(process: &Running, name: &[u16]) -> Vec<u8> {
    let mut bytes = word_bytes(&[0, process.id, 0, 0, process.threads, process.parent, process.priority, 0]);
    bytes.extend(filled_units(name, NAME_LEN));
    bytes
}

/// 一覧の一つのモジュール。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Loaded {
    /// 置いた基底。
    #[save(1)]
    pub base: u32,
    /// イメージの大きさ (見出しの SizeOfImage)。
    #[save(2)]
    pub size: u32,
    /// パス (ANSI、終わりの 0 を含めない)。
    #[save(3)]
    pub path: Vec<u8>,
    /// 参照の数。
    #[save(4)]
    pub usage: u32,
}

/// パス `path` のファイルの名前。
///
/// # 契約
/// - 後: 最後の `\` の後 (無ければ全て) @kani(toolhelp_file_name)
#[must_use]
pub fn file_name(path: &[u8]) -> &[u8] {
    let start = path.iter().rposition(|&byte| byte == b'\\').and_then(|at| at.checked_add(1));
    start.and_then(|start| path.get(start..)).absent(Absent::Omitted, path)
}

/// `units` を `length` 単位の欄に収め、残りを 0 で埋めた UTF-16 のバイト列。
///
/// # 契約
/// - 後: `length` の 2 倍のバイトで、終わりの単位は 0 @kani(toolhelp_units)
#[must_use]
pub fn filled_units(units: &[u16], length: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = units.iter().take(length.saturating_sub(1)).flat_map(|unit| unit.to_le_bytes()).collect();
    bytes.resize(length.saturating_mul(2), 0);
    bytes
}

/// `text` を `length` バイトの欄に収まる長さに切り、終わりの 0 を足す。
#[must_use]
pub fn terminated(text: &[u8], length: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = text.iter().take(length.saturating_sub(1)).copied().collect();
    bytes.push(0);
    bytes
}

/// dwSize の後の、名前より前の欄: th32ModuleID は 1、番号、二つの数、基底、大きさ、ハンドル。
#[must_use]
pub fn numbers(module: &Loaded, process: u32) -> Vec<u8> {
    word_bytes(&[1, process, module.usage, module.usage, module.base, module.size, module.base])
}

/// 32 ビットの欄の並びの、小さい端のバイト。
///
/// # 契約
/// - 後: 各欄の 4 バイトを順につないだ列 @test(entries_hold_their_fields)
///
/// 篩型で絞らない: 欄はどの値でも (写すだけ)
fn word_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}
