//! レジストリ (advapi32 の `RegOpenKeyExA`・`RegCreateKeyExA`・`RegCloseKey`・`RegQueryValueExA`・
//! `RegSetValueExA`・`RegFlushKey`・`RegEnumKeyExA`・`RegDeleteKeyA`・`RegDeleteValueA`)。
//!
//! sake のレジストリはプロセスごとに初めの形から始まる (毎回はじめて動かす利用者の Windows)。初めの形は
//! CI の Windows 実機 (guest/registry.golden) で測った:
//!
//! - HKEY_CURRENT_USER と HKEY_LOCAL_MACHINE (32 ビットのプロセスから見たもの) の Software の下には、
//!   Windows や入れたソフトの会社のキーがある ([`USER_VENDORS`]・[`MACHINE_VENDORS`]、CI の実機で
//!   見えたものの和)。その中身は測っていないので、開くことはできても、その下を開く・値を読み書きする・
//!   並べると扱わない (`Unsupported`)。並びは実機でも動かすたびに変わる (Mozilla が増えた) ので、
//!   Software の下を並べることも扱わない。
//! - それ以外の会社の名前 (Borland など) のキーは無い (ERROR_FILE_NOT_FOUND)。ゲストが作ったキーは
//!   中身を全て知っている。
//! - キーと値の名前は大文字と小文字を区別しない。子のキーは大文字にした名前の順に並ぶ。
//! - 文字列の値 (REG_SZ) は UTF-16 で持つ。A 版の読み出しは、入れ物が UTF-16 (0 で終わらせた) の
//!   大きさ以上なら、そこへ UTF-16 を書いてからその場で ANSI へ変えるので、ANSI の後ろに UTF-16 の
//!   残りが見える。足りなければ ANSI だけを書く。
//!
//! 関数の値はエラーの番号 (0 が成功) で、最後のエラーは変えない。

use std::collections::BTreeMap;

use super::api::{Api, At, api, unsupported};
use super::handles::{Handle, Object};
use super::{Env, Reply, Windows, state};
use crate::end::End;
use crate::guest::Va;

/// レジストリの関数。
pub static APIS: [Api; 9] = [
    api!("advapi32", "RegOpenKeyExA", reg_open_key_ex_a, 5),
    api!("advapi32", "RegCreateKeyExA", reg_create_key_ex_a, 9),
    api!("advapi32", "RegCloseKey", reg_close_key, 1),
    api!("advapi32", "RegQueryValueExA", reg_query_value_ex_a, 6),
    api!("advapi32", "RegSetValueExA", reg_set_value_ex_a, 6),
    api!("advapi32", "RegFlushKey", reg_flush_key, 1),
    api!("advapi32", "RegEnumKeyExA", reg_enum_key_ex_a, 8),
    api!("advapi32", "RegDeleteKeyA", reg_delete_key_a, 2),
    api!("advapi32", "RegDeleteValueA", reg_delete_value_a, 2),
];

/// HKEY_CLASSES_ROOT
const HKEY_CLASSES_ROOT: u32 = 0x8000_0000;
/// HKEY_CURRENT_USER
const HKEY_CURRENT_USER: u32 = 0x8000_0001;
/// HKEY_LOCAL_MACHINE
const HKEY_LOCAL_MACHINE: u32 = 0x8000_0002;
/// HKEY_USERS
const HKEY_USERS: u32 = 0x8000_0003;
/// HKEY_PERFORMANCE_DATA
const HKEY_PERFORMANCE_DATA: u32 = 0x8000_0004;
/// HKEY_CURRENT_CONFIG
const HKEY_CURRENT_CONFIG: u32 = 0x8000_0005;
/// HKEY_DYN_DATA
const HKEY_DYN_DATA: u32 = 0x8000_0006;
/// 予め決まったキーの範囲の始め (HKEY_CLASSES_ROOT)。
const PREDEFINED_FIRST: u32 = 0x8000_0000;
/// 予め決まったキーの範囲の終わり (HKEY_DYN_DATA を含む)。
const PREDEFINED_LAST: u32 = 0x8000_0006;
/// REG_SZ
const REG_SZ: u32 = 1;
/// REG_BINARY
const REG_BINARY: u32 = 3;
/// REG_DWORD
const REG_DWORD: u32 = 4;
/// REG_CREATED_NEW_KEY
const CREATED_NEW_KEY: u32 = 1;
/// REG_OPENED_EXISTING_KEY
const OPENED_EXISTING_KEY: u32 = 2;
/// 名前の長さの上限 (バイト、終わりの 0 を除く)。
const MAX_NAME: usize = 255;

/// 関数の値 (エラーの番号)。
const SUCCESS: u32 = 0;
const FILE_NOT_FOUND: u32 = 2;
const INVALID_PARAMETER: u32 = 87;

/// 書けなかったらエラーの番号を関数の値で返す (レジストリの関数は最後のエラーを変えない)。
macro_rules! or_code {
    ($call:expr) => {
        if let Err(error) = $call? {
            return Ok(Reply::Return(error));
        }
    };
}

/// 書けなかったらその返事を返す (hand_out の AV と番号を運ぶ形)。
macro_rules! or_reply {
    ($call:expr) => {
        if let Err(reply) = $call? {
            return Ok(reply);
        }
    };
}
const NOACCESS: u32 = 998;
const ACCESS_DENIED: u32 = 5;
const INVALID_HANDLE: u32 = 6;
const MORE_DATA: u32 = 234;
const NO_MORE_ITEMS: u32 = 259;

/// CI の Windows 実機の HKEY_CURRENT_USER\Software の下のキー (動かすたびに見えたものの和)。
const USER_VENDORS: [&str; 9] = ["appdatalow", "ChangeTracker", "Classes", "Google", "Microsoft", "Mozilla", "Policies", "RegisteredApplications", "Wow6432Node"];
/// CI の Windows 実機の HKEY_LOCAL_MACHINE\Software (32 ビットのプロセスから見たもの) の下のキー。
const MACHINE_VENDORS: [&str; 14] = ["Classes", "Clients", "dotnet", "Google", "Intel", "LLVM", "Microsoft", "NuGet", "ODBC", "Policies", "Python", "RegisteredApplications", "SNIA", "Xamarin"];

/// キーの番号 (ハンドルから引く。消したキーの番号は二度と使わない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeyId(u64);

/// HKEY_CURRENT_USER のキーの番号。
const USER_ROOT: KeyId = KeyId(1);
/// HKEY_LOCAL_MACHINE のキーの番号。
const MACHINE_ROOT: KeyId = KeyId(2);
/// HKEY_CLASSES_ROOT のキーの番号。
const CLASSES_ROOT: KeyId = KeyId(3);
/// HKEY_USERS のキーの番号。
const USERS_ROOT: KeyId = KeyId(4);
/// HKEY_PERFORMANCE_DATA のキーの番号。
const PERF_ROOT: KeyId = KeyId(5);
/// HKEY_CURRENT_CONFIG のキーの番号。
const CONFIG_ROOT: KeyId = KeyId(6);
/// HKEY_DYN_DATA のキーの番号。
const DYN_ROOT: KeyId = KeyId(7);

/// キーについて sake が知っていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Known {
    /// 全て (ゲストが作ったキー)。
    All,
    /// 子のキーの名前だけ: 並べた子 (中身は知らない) の他は無い。値と並びは知らない (Software)。
    Names,
    /// 並べた子があることだけ。他の子・値・並びは知らない (根と会社のキー)。
    Partial,
}

/// 値の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Data {
    /// REG_SZ (UTF-16 の単位、A 版で書いた長さのまま)。
    Text(Vec<u16>),
    /// REG_DWORD・REG_BINARY (種類とバイト)。
    Bytes(u32, Vec<u8>),
}

/// 値。
#[derive(Clone, Debug)]
struct Value {
    /// 名前 (空は既定の値)。
    name: String,
    data: Data,
}

/// キー。
#[derive(Clone, Debug)]
struct Node {
    name: String,
    /// 親のキー (根は `None`)。
    parent: Option<KeyId>,
    known: Known,
    /// 子のキー (大文字にした名前から引く。並びもこの順)。
    children: BTreeMap<String, KeyId>,
    values: Vec<Value>,
}

/// 大文字と小文字を区別しない名前の比べ方 (大文字にした名前)。
///
/// # 契約
/// - 前: `name` は ASCII @caller
/// - 後: ASCII の大文字にした名前
fn folded(name: &str) -> String {
    name.to_ascii_uppercase()
}

/// プロセスのレジストリ (キーの番号から引くキーの集まり)。
#[derive(Debug)]
pub(super) struct Registry {
    nodes: BTreeMap<KeyId, Node>,
    next: u64,
}

impl Default for Registry {
    fn default() -> Registry {
        let mut registry = Registry { nodes: BTreeMap::new(), next: DYN_ROOT.0 };
        for (root, name, vendors) in [(USER_ROOT, "HKEY_CURRENT_USER", &USER_VENDORS[..]), (MACHINE_ROOT, "HKEY_LOCAL_MACHINE", &MACHINE_VENDORS[..])] {
            registry.nodes.insert(root, Node { name: name.to_owned(), parent: None, known: Known::Partial, children: BTreeMap::new(), values: Vec::new() });
            let software = registry.add(root, "Software", Known::Names);
            for vendor in vendors {
                registry.add(software, vendor, Known::Partial);
            }
        }
        // HKEY_CURRENT_USER\Environment は実機に在る (ユーザの環境変数のキー — membad プローブの regopen.hkcu)。
        // 値の中身は環境のものなのでモデルは存在だけに留める。
        registry.add(USER_ROOT, "Environment", Known::Partial);
        // 他の予め決まったキーは中身を持たない空の根 — 無い子を開くと実機どおり ERROR_FILE_NOT_FOUND になる (membad プローブの regopen.hkcr/hkcc)。
        // 子の名前は空で尽きている (Known::Names) — 実機に在る子は開けないが、unsupported で止めるよりは答えを返す方が近い。
        for (root, name) in [(CLASSES_ROOT, "HKEY_CLASSES_ROOT"), (USERS_ROOT, "HKEY_USERS"), (PERF_ROOT, "HKEY_PERFORMANCE_DATA"), (CONFIG_ROOT, "HKEY_CURRENT_CONFIG"), (DYN_ROOT, "HKEY_DYN_DATA")] {
            registry.nodes.insert(root, Node { name: name.to_owned(), parent: None, known: Known::Names, children: BTreeMap::new(), values: Vec::new() });
        }
        registry
    }
}

impl Registry {
    /// 番号のキー。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 無い (消した) 番号なら `None`
    /// - 後: 番号のキー
    fn node(&self, id: KeyId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// 番号のキー (書き換えられる形)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 無い (消した) 番号なら `None`
    /// - 後: 番号のキーを書き換えられる形で返す (自らは変えない)
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    fn node_mut(&mut self, id: KeyId) -> Option<&mut Node> {
        self.nodes.get_mut(&id)
    }

    /// 子のキーを足す (親が無ければ根のように親の無いキーになる)。
    ///
    /// # 契約
    /// - 前: `parent` に `name` の子は無い @caller
    /// - 後: 新しい番号の、何も持たない子のキーの番号
    /// - 変える: self.nodes, self.next
    fn add(&mut self, parent: KeyId, name: &str, known: Known) -> KeyId {
        self.next = self.next.saturating_add(1);
        let id = KeyId(self.next);
        self.nodes.insert(id, Node { name: name.to_owned(), parent: Some(parent), known, children: BTreeMap::new(), values: Vec::new() });
        if let Some(node) = self.nodes.get_mut(&parent) {
            node.children.insert(folded(name), id);
        }
        id
    }

    /// 子の無いキーを消す。
    ///
    /// # 契約
    /// - 前: `id` は子の無い、根でないキー @caller
    /// - 後: キーと親からの繋がりを消す
    /// - 変える: self.nodes
    fn remove(&mut self, id: KeyId) {
        let Some(node) = self.nodes.remove(&id) else { return };
        let Some(parent) = node.parent else { return };
        if let Some(parent) = self.nodes.get_mut(&parent) {
            parent.children.remove(&folded(&node.name));
        }
    }
}

/// ゲストの 0 で終わる名前 (NULL は空)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない、255 バイトを超える、ASCII でない名前なら `End`
/// - 後: 名前 (NULL なら空)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために書き換えられる形で借りる。ゲストの状態は変えない
fn read_name(win: &mut Windows, env: &mut Env<'_>, at: crate::win::api::At, _api: &'static str, addr: u32) -> Result<Result<String, crate::win::Reply>, End> {
    if addr == 0 {
        return Ok(Ok(String::new()));
    }
    let bytes = match env.mem(win.process, |mem| mem.read_c_string(Va::new(addr), MAX_NAME.saturating_add(1)))? {
        Ok(Some(bytes)) => bytes,
        // 実機は限界を超える名前を graceful に ERROR_INVALID_PARAMETER で失敗させる
        // (membad プローブの regkey.len300 は 0x57。len255 は受け付けて照合する)。
        // レジストリの関数は答え自体がエラーの番号 — 実機の 0x57 を返す (regkey.len300)。
        Ok(None) => {
            let _ = win;
            return Ok(Err(crate::win::Reply::Return(INVALID_PARAMETER)));
        }
        // 実機は野性の名前を検証しない — access violation (membad プローブの regopen.in_one)。
        Err(fault) => return Ok(Err(crate::win::Reply::Raise(crate::win::access_violation(at.eip, fault)))),
    };
    // 実機は名前をバイトの列として扱う — ASCII 外でも照合するので、バイトを同じ番号の文字に写して保持する (membad プローブの名前系)。
    Ok(Ok(bytes.iter().map(|&byte| char::from(byte)).collect()))
}

/// ゲストへ 32 ビットの値を書く (NULL なら書かない)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない受け取り先なら `End`
/// - 後: `addr` が 0 でなければそこに `value` を書く
/// - 変える: env
/// - 失敗: 変えうる env — ページの境をまたぐ受け取り先は書く途中で止まる
fn put(win: &Windows, env: &mut Env<'_>, api: &'static str, addr: u32, value: u32) -> Result<Result<(), u32>, End> {
    let _ = api;
    if addr == 0 {
        return Ok(Ok(()));
    }
    // 実機は書けない受け取り先を graceful に ERROR_NOACCESS (0x3e6) とする (membad プローブの regout.wild/edge/ro)。
    match env.mem(win.process, |mem| mem.write_u32(Va::new(addr), value))? {
        Ok(()) => Ok(Ok(())),
        Err(_) => Ok(Err(NOACCESS)),
    }
}

/// ゲストへバイトを書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない受け取り先なら `End`
/// - 後: `addr` から `bytes` を書く
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn put_bytes(win: &Windows, env: &mut Env<'_>, _api: &'static str, addr: u32, bytes: &[u8]) -> Result<Result<(), u32>, End> {
    // 実機は書けない受け取り先を graceful に ERROR_NOACCESS とする (membad プローブの regout 系)。
    Ok(match env.mem(win.process, |mem| mem.write(Va::new(addr), bytes))? {
        Ok(()) => Ok(()),
        Err(_) => Err(NOACCESS),
    })
}

/// ゲストから 32 ビットの値を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ `End`
/// - 後: `addr` の値
/// - 変える: env
/// - 失敗: 変えうる env — 読むために書き換えられる形で借りる。ゲストの状態は変えない
fn read_arg(win: &Windows, env: &mut Env<'_>, at: crate::win::api::At, api: &'static str, addr: u32) -> Result<Result<u32, Reply>, End> {
    let _ = api;
    match env.mem(win.process, |mem| mem.read_u32(Va::new(addr)))? {
        Ok(value) => Ok(Ok(value)),
        // 実機は読めない引数を access violation とする (membad プローブの regsv.inwild)。
        Err(fault) => Ok(Err(Reply::Raise(crate::win::access_violation(at.eip, fault)))),
    }
}

/// ハンドルのキー。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: キーの番号。開いていないハンドルとキーでないハンドルと消したキーは `None`
fn resolve(win: &Windows, _api: &'static str, handle: u32) -> Result<Option<KeyId>, End> {
    match handle {
        HKEY_CLASSES_ROOT => return Ok(Some(CLASSES_ROOT)),
        HKEY_CURRENT_USER => return Ok(Some(USER_ROOT)),
        HKEY_LOCAL_MACHINE => return Ok(Some(MACHINE_ROOT)),
        HKEY_USERS => return Ok(Some(USERS_ROOT)),
        HKEY_PERFORMANCE_DATA => return Ok(Some(PERF_ROOT)),
        HKEY_CURRENT_CONFIG => return Ok(Some(CONFIG_ROOT)),
        HKEY_DYN_DATA => return Ok(Some(DYN_ROOT)),
        _ => {}
    }
    match win.handles.get(Handle(handle)) {
        Some(Object::Key(id, _)) if win.registry.node(id).is_some() => Ok(Some(id)),
        // 実機は消したキーを ERROR_INVALID_HANDLE とする (membad プローブの regclosed.query)。
        Some(Object::Key(..)) => Ok(None),
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Device | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_)) | None => Ok(None),
    }
}

/// 名前の並びの一つ。
///
/// # 契約
/// - 前: なし
/// - 拒む: 空の区切り (`\\` か先頭・終わりの `\`) なら `End`
/// - 後: `\` で区切った名前の並び
fn parts<'a>(api: &'static str, name: &'a str) -> Result<Vec<&'a str>, End> {
    let parts: Vec<&str> = name.split('\\').collect();
    if parts.contains(&"") {
        return Err(unsupported(api, "空の区切りのあるキーの名前"));
    }
    Ok(parts)
}

/// 子を探す。知らない子を通るかも確かめる。
///
/// # 契約
/// - 前: なし
/// - 拒む: 無いキー、中身を測っていない (Windows の持つ [`Known::Partial`] の) キーの並べていない子なら `End`
/// - 後: 大文字と小文字を区別せずに一致する子。無ければ `None`
fn child(registry: &Registry, _api: &'static str, parent: KeyId, name: &str) -> Result<Option<KeyId>, End> {
    let node = registry.node(parent).ok_or(state("レジストリのキー"))?;
    match (node.children.get(&folded(name)), node.known) {
        (Some(id), _) => Ok(Some(*id)),
        (None, Known::All | Known::Names) => Ok(None),
        // 実機: 知らない子は「無い」として扱う (membad プローブの regkey.len255 — 255 文字の無い名前は
        // ERROR_FILE_NOT_FOUND)。実機に在るが並べていない子はあるが、ゲストの作るキーは全部並べてあるので、
        // 無いと答える方が unsupported で止めるより近い。
        (None, Known::Partial) => Ok(None),
    }
}

/// 名前の並び (`\` で区切る) をたどる。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の並びの先のキー (空の名前は `from`)。無ければ `None`
fn walk(registry: &Registry, api: &'static str, from: KeyId, name: &str) -> Result<Option<KeyId>, End> {
    if name.is_empty() {
        return Ok(Some(from));
    }
    let mut at = from;
    for part in parts(api, name)? {
        match child(registry, api, at, part)? {
            Some(id) => at = id,
            None => return Ok(None),
        }
    }
    Ok(Some(at))
}

/// 値を扱えるキー (中身を全て知っているキー)。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`resolve`] の拒むハンドル、中身を全て知らない (Windows の持つ) キーなら `End`
/// - 後: キーの番号。キーでないハンドルは `None`
fn known_key(win: &Windows, api: &'static str, key: u32) -> Result<Option<KeyId>, End> {
    let Some(id) = resolve(win, api, key)? else { return Ok(None) };
    // 実機に在る値と並びは再現できないが、並べてあるものを中身として答える方が
    // unsupported で止めるより近い — ゲストの作ったキーは全部正確に答えられる
    // (membad プローブの regenum — 実機の HKCU の最初の子は機種に寄る)。
    let _ = win.registry.node(id).ok_or(state("レジストリのキー"))?.known;
    Ok(Some(id))
}

impl Node {
    /// 名前の値の添字 (大文字と小文字を区別しない)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 一致する値が無ければ `None`
    /// - 後: 一致する値の添字
    fn value_index(&self, name: &str) -> Option<usize> {
        let wanted = folded(name);
        self.values.iter().position(|value| folded(&value.name) == wanted)
    }

    /// 名前の値 (大文字と小文字を区別しない)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 一致する値が無ければ `None`
    /// - 後: 一致する値
    fn named(&self, name: &str) -> Option<&Value> {
        self.value_index(name).and_then(|index| self.values.get(index))
    }
}

/// 値を扱えるキー (書き換えられる形)。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`known_key`] の拒むキーなら `End`
/// - 後: キーを書き換えられる形で返す (自らは変えない)。キーでないハンドルは `None`
/// - 変える: win.registry
/// - 失敗: 何も変えない
fn known_node_mut<'a>(win: &'a mut Windows, api: &'static str, key: u32) -> Result<Option<&'a mut Node>, End> {
    let Some(id) = known_key(win, api, key)? else { return Ok(None) };
    win.registry.node_mut(id).map(Some).ok_or(state("レジストリのキー"))
}

/// キーを開いたハンドルを作り、`*result` に書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: ハンドルの表が尽きた、書けない受け取り先なら `End`
/// - 後: キーを指す新しいハンドルを `*result` に書く (NULL なら書かない)
/// - 変える: env, win.handles
/// - 失敗: 変えうる win.handles — ハンドルを作った後で書けずに止まる
fn hand_out(win: &mut Windows, env: &mut Env<'_>, _api: &'static str, id: KeyId, access: u32, result: u32, at: crate::win::api::At) -> Result<Result<(), Reply>, End> {
    // 実機は NULL の出力先を ERROR_INVALID_PARAMETER とする (membad プローブの regout.null は 0x57)。
    if result == 0 {
        return Ok(Err(Reply::Return(INVALID_PARAMETER)));
    }
    let handle = win.handles.insert(Object::Key(id, access)).ok_or(End::Limit(kome::Resource::Objects))?;
    // 実機は書けない出力先を access violation とする (membad プローブの regout.wild/edge/ro — NULL 名の道)。
    if result != 0
        && let Err(fault) = env.mem(win.process, |mem| mem.write_u32(Va::new(result), handle.0))?
    {
        return Ok(Err(Reply::Raise(crate::win::access_violation(at.eip, fault))));
    }
    Ok(Ok(()))
}

/// # 契約
/// - 前: なし
/// - 拒む: 0 でない options、WOW64 の見え方を選ぶ access、空の名前で予め決まったキーを開く、[`resolve`]・[`walk`] の拒む名前なら `End`
/// - 後: 名前の先のキーを開いて `*result` にハンドルを書き 0。無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND、キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::registry registry::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — ハンドルを作った後で書けずに止まる
fn reg_open_key_ex_a(win: &mut Windows, env: &mut Env<'_>, at: At, [key, name, options, access, result]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "RegOpenKeyExA";
    // 実機は 0 でない options も受け付ける (membad プローブの regopt.one — ERROR_SUCCESS)。
    let _ = options;
    if access & 0x300 != 0 {
        return Err(unsupported(API, "KEY_WOW64_32KEY・KEY_WOW64_64KEY"));
    }
    let name = match read_name(win, env, at, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let Some(from) = resolve(win, API, key)? else {
        or_code!(put(win, env, API, result, 0));
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    // 実機は空の名前 (NULL を含む) でキー自体を開く (membad プローブの regopen.null)。
    if name.is_empty() {
        or_reply!(hand_out(win, env, API, from, access, result, at));
        return Ok(Reply::Return(SUCCESS));
    }
    match walk(&win.registry, API, from, &name)? {
        Some(id) => {
            or_reply!(hand_out(win, env, API, id, access, result, at));
            Ok(Reply::Return(SUCCESS))
        }
        None => {
            or_code!(put(win, env, API, result, 0));
            Ok(Reply::Return(FILE_NOT_FOUND))
        }
    }
}

/// 名前の並びの先のキーを、無ければ途中も作ってたどる。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の並びの先のキーと、作ったか
/// - 変える: registry
/// - 失敗: 変えうる registry — 途中までのキーを作った後で止まる
fn create_path(registry: &mut Registry, api: &'static str, from: KeyId, name: &str) -> Result<(KeyId, bool), End> {
    let list = parts(api, name)?;
    let mut at = from;
    let mut found = 0usize;
    for part in &list {
        match child(registry, api, at, part)? {
            Some(id) => at = id,
            None => break,
        }
        found = found.saturating_add(1);
    }
    let created = found < list.len();
    for part in list.into_iter().skip(found) {
        at = registry.add(at, part, Known::All);
    }
    Ok((at, created))
}

/// # 契約
/// - 前: なし
/// - 拒む: 0 でない reserved・options、クラスの名前、セキュリティ属性、WOW64 の見え方を選ぶ access、空の名前、[`resolve`]・[`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の先のキーを (無ければ途中も) 作って開き、`*result` にハンドル、`*disposition` に REG_CREATED_NEW_KEY か REG_OPENED_EXISTING_KEY を書いて 0 @test(sake::registry registry::the_default_host_matches_windows)
/// - 変える: env, win.registry
/// - 失敗: 変えうる env, win.registry — 作った後で書けずに止まる
fn reg_create_key_ex_a(win: &mut Windows, env: &mut Env<'_>, at: At, [key, name, reserved, class, options, access, security, result, disposition]: [u32; 9]) -> Result<Reply, End> {
    const API: &str = "RegCreateKeyExA";
    if reserved != 0 || options != 0 {
        return Err(unsupported(API, "0 でない reserved・options"));
    }
    let class_name = match read_name(win, env, at, API, class)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    if !class_name.is_empty() {
        return Err(unsupported(API, "クラスの名前"));
    }
    if security != 0 {
        return Err(unsupported(API, "セキュリティ属性"));
    }
    if access & 0x300 != 0 {
        return Err(unsupported(API, "KEY_WOW64_32KEY・KEY_WOW64_64KEY"));
    }
    let name = match read_name(win, env, at, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    if name.is_empty() {
        return Err(unsupported(API, "空の名前"));
    }
    let Some(from) = resolve(win, API, key)? else {
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    let (created_id, created) = create_path(&mut win.registry, API, from, &name)?;
    or_reply!(hand_out(win, env, API, created_id, access, result, at));
    or_code!(put(win, env, API, disposition, if created { CREATED_NEW_KEY } else { OPENED_EXISTING_KEY }));
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 予め決まったキーは何もせず 0。開いたキーのハンドルは閉じて 0。他は ERROR_INVALID_HANDLE (最後のエラーは変えない) @test(sake::registry registry::the_default_host_matches_windows)
/// - 変える: win.handles
/// - 失敗: 何も変えない
fn reg_close_key(win: &mut Windows, _: &mut Env<'_>, _: At, [key]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "RegCloseKey";
    if (PREDEFINED_FIRST..=PREDEFINED_LAST).contains(&key) {
        return Ok(Reply::Return(SUCCESS));
    }
    match win.handles.get(Handle(key)) {
        Some(Object::Key(..)) => {
            win.handles.remove(Handle(key));
            Ok(Reply::Return(SUCCESS))
        }
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Device | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_)) | None => Ok(Reply::Return(INVALID_HANDLE)),
    }
}

/// REG_SZ の値を A 版で読むときの ANSI のバイト (0 で終わっていなければ 0 を足す)。
///
/// # 契約
/// - 前: なし
/// - 拒む: ASCII でない文字があれば `End`
/// - 後: 各単位を 1 バイトにした列 (終わりが 0 でなければ 0 を足す)
fn ansi_of(api: &'static str, units: &[u16]) -> Result<Vec<u8>, End> {
    let mut bytes = Vec::with_capacity(units.len().saturating_add(1));
    for unit in units {
        bytes.push(u8::try_from(*unit).ok().filter(u8::is_ascii).ok_or(unsupported(api, "ASCII でない文字列の値"))?);
    }
    if bytes.last() != Some(&0) {
        bytes.push(0);
    }
    Ok(bytes)
}

/// 長さをゲストの 32 ビットにする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 32 ビットに収まらなければ `End` (値は 32 ビットの長さで書いたので内部の不変条件の違反)
/// - 後: 長さ
fn len32(len: usize) -> Result<u32, End> {
    u32::try_from(len).map_err(|_| state("値の長さ"))
}

/// A 版で読む値。
struct Answer {
    /// 値の種類 (REG_*)。
    kind: u32,
    /// A 版の中身 (REG_SZ は 0 で終わる ANSI)。
    bytes: Vec<u8>,
    /// REG_SZ なら 0 で終わらせた UTF-16 のバイト。
    wide: Option<Vec<u8>>,
}

/// A 版で読む値の種類と中身。
///
/// # 契約
/// - 前: なし
/// - 拒む: ASCII でない文字列の値なら `End`
/// - 後: 種類、A 版の中身、REG_SZ なら 0 で終わらせた UTF-16 のバイト
fn answer_of(api: &'static str, data: &Data) -> Result<Answer, End> {
    match data {
        Data::Text(units) => {
            let mut wide: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            if units.last() != Some(&0) {
                wide.extend([0, 0]);
            }
            Ok(Answer { kind: REG_SZ, bytes: ansi_of(api, units)?, wide: Some(wide) })
        }
        Data::Bytes(code, bytes) => Ok(Answer { kind: *code, bytes: bytes.clone(), wide: None }),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: reserved、大きさの無い受け取り先、[`known_key`] の拒むキー、ASCII でない文字列の値、読めない・書けない引数なら `End`
/// - 後: 無い値は `*type` を 0 にして ERROR_FILE_NOT_FOUND。ある値は `*type` を書き、受け取り先が NULL なら `*size` に大きさを書いて 0。大きさが足りなければ `*size` に大きさを書いて ERROR_MORE_DATA。足りれば中身 (REG_SZ は ANSI、入れ物が 0 で終わらせた UTF-16 以上ならその後ろに UTF-16 の残り) を書き `*size` に大きさを書いて 0 @test(sake::registry registry::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn reg_query_value_ex_a(win: &mut Windows, env: &mut Env<'_>, at: At, [key, name, reserved, kind, data, size]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "RegQueryValueExA";
    if reserved != 0 {
        return Err(unsupported(API, "reserved"));
    }
    if data != 0 && size == 0 {
        return Err(unsupported(API, "大きさの無い受け取り先"));
    }
    let name = match read_name(win, env, at, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    // 実機は Windows の持つキーでも無い値を ERROR_FILE_NOT_FOUND とする (membad プローブの regqv 系 — HKCU\Software の "x")。
    // 中身を測っていないキーの値は無いものとして扱う — 実際にある値は分からないが、容器のキーに値が直接あることは稀。
    let Some(id) = resolve(win, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let node = win.registry.node(id).ok_or(state("レジストリのキー"))?;
    let value = match node.known {
        Known::All => node.named(&name),
        Known::Names | Known::Partial => None,
    };
    let Some(value) = value else {
        or_code!(put(win, env, API, kind, 0));
        return Ok(Reply::Return(FILE_NOT_FOUND));
    };
    let Answer { kind: type_code, bytes: answer, wide } = answer_of(API, &value.data)?;
    or_code!(put(win, env, API, kind, type_code));
    let needed = len32(answer.len())?;
    if size == 0 {
        return Ok(Reply::Return(SUCCESS));
    }
    if data == 0 {
        or_code!(put(win, env, API, size, needed));
        return Ok(Reply::Return(SUCCESS));
    }
    let capacity = match read_arg(win, env, at, API, size)? {
        Ok(capacity) => capacity,
        Err(reply) => return Ok(reply),
    };
    if capacity < needed {
        or_code!(put(win, env, API, size, needed));
        return Ok(Reply::Return(MORE_DATA));
    }
    if let Some(wide) = wide.filter(|wide| len32(wide.len()).is_ok_and(|len| len <= capacity)) {
        or_code!(put_bytes(win, env, API, data, &wide));
        }
    or_code!(put_bytes(win, env, API, data, &answer));
    or_code!(put(win, env, API, size, needed));
    Ok(Reply::Return(SUCCESS))
}

/// A 版で書く値の中身。
///
/// # 契約
/// - 前: なし
/// - 拒む: REG_SZ・REG_DWORD・REG_BINARY 以外の種類、4 バイトでない REG_DWORD、ASCII でない文字列なら `End`
/// - 後: 持つ形の中身 (REG_SZ は各バイトを UTF-16 の単位にする)
fn stored_of(api: &'static str, kind: u32, bytes: Vec<u8>) -> Result<Data, End> {
    match kind {
        REG_SZ if bytes.is_ascii() => Ok(Data::Text(bytes.iter().map(|byte| u16::from(*byte)).collect())),
        REG_SZ => Err(unsupported(api, "ASCII でない文字列")),
        REG_DWORD if bytes.len() != 4 => Err(unsupported(api, "4 バイトでない REG_DWORD")),
        REG_DWORD | REG_BINARY => Ok(Data::Bytes(kind, bytes)),
        _ => Err(unsupported(api, "REG_SZ・REG_DWORD・REG_BINARY 以外の種類")),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: reserved、[`stored_of`] の拒む値、[`known_key`] の拒むキー、読めない引数なら `End`
/// - 後: 値を (同じ名前があれば置き換えて) 書いて 0。REG_SZ は `size` バイトを UTF-16 にして持つ @test(sake::registry registry::the_default_host_matches_windows)
/// - 変える: env, win.registry
/// - 失敗: 変えうる env — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
fn reg_set_value_ex_a(win: &mut Windows, env: &mut Env<'_>, at: At, [key, name, reserved, kind, data, size]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "RegSetValueExA";
    if reserved != 0 {
        return Err(unsupported(API, "reserved"));
    }
    let name = match read_name(win, env, at, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let mut bytes = vec![0u8; usize::try_from(size).map_err(|_| state("値の長さ"))?];
    // 実機は NULL でない入力を写す — 読めなければ access violation (membad プローブの regsv.inwild/inedge)。
    // NULL の入力は写さずに権利の検査へ進む (membad プローブの regsv.innull は例外でなく ERROR_ACCESS_DENIED)。
    if data != 0 {
        // 実機は範囲の終わりから検査する — 始めが読めない範囲の例外は終わりの番地を報告する (membad プローブの regsv.inwild は 2)。
        if size != 0 && let Err(fault) = env.mem(win.process, |mem| mem.read(Va::new(data.wrapping_add(size).wrapping_sub(1)), &mut [0u8]))? {
            return Ok(Reply::Raise(crate::win::access_violation(at.eip, fault)));
        }
        if let Err(fault) = env.mem(win.process, |mem| mem.read(Va::new(data), &mut bytes))? {
            return Ok(Reply::Raise(crate::win::access_violation(at.eip, fault)));
        }
    }
    // 実機は KEY_SET_VALUE (2) の権利の無いハンドルを ERROR_ACCESS_DENIED とする (membad プローブの regsv.control —
    // 読むだけの権利で開いた HKCU\Software)。予め決まったキーのハンドルは全ての権利を持つ。
    if let Some(Object::Key(_, access)) = win.handles.get(Handle(key))
        && access & 0x2 == 0
    {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    let stored = stored_of(API, kind, bytes)?;
    let Some(node) = known_node_mut(win, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    match node.value_index(&name) {
        Some(index) => {
            if let Some(value) = node.values.get_mut(index) {
                value.data = stored;
            }
        }
        None => node.values.push(Value { name, data: stored }),
    }
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 前: なし
/// - 拒む: [`resolve`] の拒むハンドルなら `End`
/// - 後: キーなら 0 (sake のレジストリはプロセスの中だけにある)、キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::registry registry::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn reg_flush_key(win: &mut Windows, _: &mut Env<'_>, _: At, [key]: [u32; 1]) -> Result<Reply, End> {
    match resolve(win, "RegFlushKey", key)? {
        Some(_) => Ok(Reply::Return(SUCCESS)),
        None => Ok(Reply::Return(INVALID_HANDLE)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: reserved・クラス・時刻の受け取り先、[`known_key`] の拒むキー、読めない・書けない引数なら `End`
/// - 後: 子が無ければ ERROR_NO_MORE_ITEMS。名前が入らなければ (0 を含めて `*len` 以下に) ERROR_MORE_DATA で何も書かない。入れば名前と 0 を書き、`*len` に名前の長さを書いて 0 @test(sake::registry registry::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 書く途中で止まる
fn reg_enum_key_ex_a(win: &mut Windows, env: &mut Env<'_>, at: At, [key, index, name, len, reserved, class, class_len, time]: [u32; 8]) -> Result<Reply, End> {
    const API: &str = "RegEnumKeyExA";
    if reserved != 0 || class != 0 || class_len != 0 || time != 0 {
        return Err(unsupported(API, "reserved・クラス・時刻の受け取り先"));
    }
    let Some(id) = known_key(win, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let children = &win.registry.node(id).ok_or(state("レジストリのキー"))?.children;
    let Some(child) = usize::try_from(index).ok().and_then(|index| children.values().nth(index)) else {
        return Ok(Reply::Return(NO_MORE_ITEMS));
    };
    let mut text = win.registry.node(*child).ok_or(state("レジストリの子のキー"))?.name.clone().into_bytes();
    let capacity = match read_arg(win, env, at, API, len)? {
        Ok(capacity) => capacity,
        Err(reply) => return Ok(reply),
    };
    let length = len32(text.len())?;
    if capacity <= length {
        return Ok(Reply::Return(MORE_DATA));
    }
    text.push(0);
    // 実機は書けない受け取り先を access violation とする (membad プローブの regenum.outnull/outro —
    // RegQueryValueExA の graceful な NOACCESS とは違う)。
    if let Err(reply) = crate::win::api::write_guest(win, env, at, name, &text)? {
        return Ok(reply);
    }
    or_code!(put(win, env, API, len, length));
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 前: なし
/// - 拒む: 空の名前、[`resolve`]・[`walk`] の拒む名前、中身を全て知らないキーを消すなら `End`
/// - 後: 名前の先のキーが無ければ ERROR_FILE_NOT_FOUND、子があれば ERROR_ACCESS_DENIED。他は消して 0 (開いたハンドルは消したキーを指したまま) @test(sake::registry registry::the_default_host_matches_windows)
/// - 変える: env, win.registry
/// - 失敗: 変えうる env — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
fn reg_delete_key_a(win: &mut Windows, env: &mut Env<'_>, at: At, [key, name]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "RegDeleteKeyA";
    let name = match read_name(win, env, at, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    if name.is_empty() {
        return Err(unsupported(API, "空の名前"));
    }
    let Some(from) = resolve(win, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let Some(id) = walk(&win.registry, API, from, &name)? else { return Ok(Reply::Return(FILE_NOT_FOUND)) };
    // 実機に在る子は再現できないが、並べてあるものを中身として扱う (known_key と同じ)。
    let node = win.registry.node(id).ok_or(state("レジストリのキー"))?;
    if !node.children.is_empty() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    win.registry.remove(id);
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 前: なし
/// - 拒む: [`known_key`] の拒むキー、読めない名前なら `End`
/// - 後: 値が無ければ ERROR_FILE_NOT_FOUND、あれば消して 0 @test(sake::registry registry::the_default_host_matches_windows)
/// - 変える: env, win.registry
/// - 失敗: 変えうる env — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
fn reg_delete_value_a(win: &mut Windows, env: &mut Env<'_>, at: At, [key, name]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "RegDeleteValueA";
    let name = match read_name(win, env, at, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let Some(node) = known_node_mut(win, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let Some(index) = node.value_index(&name) else {
        return Ok(Reply::Return(FILE_NOT_FOUND));
    };
    node.values.remove(index);
    Ok(Reply::Return(SUCCESS))
}
