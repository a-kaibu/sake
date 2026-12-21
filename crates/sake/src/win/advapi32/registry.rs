//! レジストリ (advapi32 の `RegOpenKeyExA`・`RegCreateKeyExA`・`RegCloseKey`・`RegQueryValueExA`・
//! `RegSetValueExA`・`RegFlushKey`・`RegEnumKeyExA`・`RegDeleteKeyA`・`RegDeleteValueA`)。W 版は [`wide`]。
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
//! - キーと値の名前は UTF-16 で持ち、大文字と小文字を区別しない。子のキーは大文字にした名前の順に並ぶ。
//! - 文字列の値 (REG_SZ) は UTF-16 で持つ。A 版の読み出しは、入れ物が UTF-16 (0 で終わらせた) の
//!   大きさ以上なら、そこへ UTF-16 を書いてからその場で ANSI へ変えるので、ANSI の後ろに UTF-16 の
//!   残りが見える。足りなければ ANSI だけを書く。
//!
//! 関数の値はエラーの番号 (0 が成功) で、最後のエラーは変えない。

mod answers;
mod names;
#[cfg(kani)]
mod proofs;
mod rights;
pub(super) mod wide;

use answers::{empty_name_handle, value_listing};
use names::{BACKSLASH, Spelling, child, parts, walk};
pub use rights::KeyRights;
use crate::win::cases::Advapi32Case;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use crate::win::api::{Api, api, unsupported};
use crate::win::handles::{Handle, Object};
use crate::win::{Reply, state};
use crate::win::ctx::Ctx;
use crate::win::advapi32::Advapi32;
use crate::end::End;
use crate::guest::Va;

/// レジストリの関数。
pub static APIS: [Api; 11] = [
    api!(Advapi32, "RegEnumValueA", reg_enum_value_a),
    api!(Advapi32, "RegOpenKeyA", reg_open_key_a),
    api!(Advapi32, "RegOpenKeyExA", reg_open_key_ex_a),
    api!(Advapi32, "RegCreateKeyExA", reg_create_key_ex_a),
    api!(Advapi32, "RegCloseKey", reg_close_key),
    api!(Advapi32, "RegQueryValueExA", reg_query_value_ex_a),
    api!(Advapi32, "RegSetValueExA", reg_set_value_ex_a),
    api!(Advapi32, "RegFlushKey", reg_flush_key),
    api!(Advapi32, "RegEnumKeyExA", reg_enum_key_ex_a),
    api!(Advapi32, "RegDeleteKeyA", reg_delete_key_a),
    api!(Advapi32, "RegDeleteValueA", reg_delete_value_a),
];

/// HKEY_CURRENT_USER
const HKEY_CURRENT_USER: u32 = 0x8000_0001;
/// HKEY_LOCAL_MACHINE
const HKEY_LOCAL_MACHINE: u32 = 0x8000_0002;
/// KEY_WOW64_32KEY と KEY_WOW64_64KEY
const WOW64_VIEW: u32 = 0x300;
/// 予め決まったキーの範囲の始め (HKEY_CLASSES_ROOT)。
const PREDEFINED_FIRST: u32 = 0x8000_0000;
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
/// 名前の長さの上限 (A 版はバイト、W 版は UTF-16 の単位。終わりの 0 を除く)。
const MAX_NAME: usize = 255;

/// 関数の値 (エラーの番号)。
const SUCCESS: u32 = 0;
const FILE_NOT_FOUND: u32 = 2;
const ACCESS_DENIED: u32 = 5;
const INVALID_HANDLE: u32 = 6;
const MORE_DATA: u32 = 234;
const NO_MORE_ITEMS: u32 = 259;
/// ERROR_BAD_PATHNAME: 先頭が `\` の名前を RegOpenKeyExA で開く (guest/regslash.golden)。
const BAD_PATHNAME: u32 = 161;

/// CI の Windows 実機の HKEY_CURRENT_USER\Software の下のキー (動かすたびに見えたものの和)。
const USER_VENDORS: [&str; 9] = ["appdatalow", "ChangeTracker", "Classes", "Google", "Microsoft", "Mozilla", "Policies", "RegisteredApplications", "Wow6432Node"];
/// CI の Windows 実機の HKEY_LOCAL_MACHINE\Software (32 ビットのプロセスから見たもの) の下のキー。
const MACHINE_VENDORS: [&str; 14] = ["Classes", "Clients", "dotnet", "Google", "Intel", "LLVM", "Microsoft", "NuGet", "ODBC", "Policies", "Python", "RegisteredApplications", "SNIA", "Xamarin"];

/// CI の Windows 実機の HKEY_LOCAL_MACHINE\Software\Microsoft\Direct3D (32 ビットのプロセスから見たもの) の子のキー。
const DIRECT3D_KEYS: [&str; 3] = ["Drivers", "DX6TextureEnumInclusionList", "MostRecentApplication"];

/// キーの番号 (ハンドルから引く。消したキーの番号は二度と使わない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeyId(u64);

/// HKEY_CURRENT_USER のキーの番号。
const USER_ROOT: KeyId = KeyId(1);
/// HKEY_LOCAL_MACHINE のキーの番号。
const MACHINE_ROOT: KeyId = KeyId(2);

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
    /// 名前 (UTF-16 の単位。空は既定の値)。
    name: Vec<u16>,
    data: Data,
}

/// キー。
#[derive(Clone, Debug)]
struct Node {
    /// 名前 (UTF-16 の単位)。
    name: Vec<u16>,
    /// 親のキー (根は `None`)。
    parent: Option<KeyId>,
    known: Known,
    /// 子のキー (大文字にした名前から引く。並びもこの順)。
    children: BTreeMap<Vec<u16>, KeyId>,
    values: Vec<Value>,
}

/// 大文字と小文字を区別しない名前の比べ方 (大文字にした名前)。
///
/// # 契約
/// - 後: 各単位を測った大文字の表 ([`crate::host::fold_unit`]) で写した名前 @test(sake::guests regw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::spec(fn(&[u16]) -> Vec<u16>)]
fn folded(name: &[u16]) -> Vec<u16> {
    name.iter().map(|unit| crate::host::fold_unit(*unit)).collect()
}

/// ASCII の決まった名前の UTF-16 の単位。
///
/// # 契約
/// - 後: `name` の UTF-16 の単位
fn units(name: &str) -> Vec<u16> {
    name.encode_utf16().collect()
}

/// プロセスのレジストリ (キーの番号から引くキーの集まり)。
#[derive(Debug)]
pub(in crate::win) struct Registry {
    nodes: BTreeMap<KeyId, Node>,
    next: u64,
}

impl Default for Registry {
    fn default() -> Registry {
        let mut registry = Registry { nodes: BTreeMap::new(), next: MACHINE_ROOT.0 };
        for (root, name, vendors) in [(USER_ROOT, "HKEY_CURRENT_USER", &USER_VENDORS[..]), (MACHINE_ROOT, "HKEY_LOCAL_MACHINE", &MACHINE_VENDORS[..])] {
            registry.nodes.insert(root, Node { name: units(name), parent: None, known: Known::Partial, children: BTreeMap::new(), values: Vec::new() });
            let software = registry.add(root, &units("Software"), Known::Names);
            for vendor in vendors {
                let id = registry.add(software, &units(vendor), Known::Partial);
                if root == MACHINE_ROOT && *vendor == "Microsoft" {
                    // HKEY_LOCAL_MACHINE\Software\Microsoft\Direct3D は値が無く、子のキーは三つ (guest/regopen.golden の d3d.*)。
                    let direct3d = registry.add(id, &units("Direct3D"), Known::All);
                    for child in DIRECT3D_KEYS {
                        registry.add(direct3d, &units(child), Known::Partial);
                    }
                }
            }
        }
        registry
    }
}

impl Registry {
    /// 番号のキー。
    ///
    /// # 契約
    /// - 拒む: 無い (消した) 番号なら `None`
    /// - 後: 番号のキー
    fn node(&self, id: KeyId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// 番号のキー (書き換えられる形)。
    ///
    /// # 契約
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
    fn add(&mut self, parent: KeyId, name: &[u16], known: Known) -> KeyId {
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

/// ゲストの 0 で終わる A 版の名前 (NULL は空)。
///
/// # 契約
/// - 拒む: 読めない、255 バイトを超える、ASCII でない名前なら `End`
/// - 後: 名前の UTF-16 の単位 (NULL なら空)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32) -> Result<Vec<u16>, End>)]
fn read_name(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, addr: u32) -> Result<Vec<u16>, End> {
    if addr == 0 {
        return Ok(Vec::new());
    }
    let bytes = abi::read_name(ctx.process(), ctx.env(), Va::new(addr), MAX_NAME, unsupported(api, Advapi32Case::NameOver255)).or_unsupported(api, Advapi32Case::UnreadableName)?;
    if bytes.is_ascii() { Ok(bytes.into_iter().map(u16::from).collect()) } else { Err(unsupported(api, Advapi32Case::NonAsciiName)) }
}

/// ゲストへ 32 ビットの値を書く (NULL なら書かない)。
///
/// # 契約
/// - 拒む: 書けない受け取り先なら `End`
/// - 後: `addr` が 0 でなければそこに `value` を書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページの境をまたぐ受け取り先は書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32, u32) -> Result<(), End>)]
fn put(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, addr: u32, value: u32) -> Result<(), End> {
    if addr == 0 {
        return Ok(());
    }
    abi::write_u32(ctx.process(), ctx.env(), Va::new(addr), value).or_fault()?.map_err(|_| unsupported(api, Advapi32Case::UnwritableReceiver))
}

/// ゲストへバイトを書く。
///
/// # 契約
/// - 拒む: 書けない受け取り先なら `End`
/// - 後: `addr` から `bytes` を書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32, &[u8]) -> Result<(), End>)]
fn put_bytes(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, addr: u32, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr), bytes).or_fault()?.map_err(|_| unsupported(api, Advapi32Case::UnwritableReceiver))
}

/// ゲストから 32 ビットの値を読む。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: `addr` の値
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32) -> Result<u32, End>)]
fn read_arg(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, addr: u32) -> Result<u32, End> {
    abi::read_value::<u32>(ctx.process(), ctx.env(), Va::new(addr)).or_fault()?.map_err(|_| unsupported(api, Advapi32Case::UnreadableArgs))
}

/// ハンドルの指すキーと、ハンドルを開いたときの権利。
#[derive(Clone, Copy, Debug)]
struct Opened {
    id: KeyId,
    rights: KeyRights,
}

/// ハンドルのキー。
///
/// # 契約
/// - 拒む: HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキー、消したキーのハンドルなら `End`
/// - 後: キーの番号と権利 (予め決まったキーは全ての権利)。開いていないハンドルとキーでないハンドルは `None`
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Advapi32>, &str, u32) -> Result<Option<Opened>, End>)]
fn resolve(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, handle: u32) -> Result<Option<Opened>, End> {
    match handle {
        HKEY_CURRENT_USER => return Ok(Some(Opened { id: USER_ROOT, rights: KeyRights::ALL })),
        HKEY_LOCAL_MACHINE => return Ok(Some(Opened { id: MACHINE_ROOT, rights: KeyRights::ALL })),
        _ if handle >= PREDEFINED_FIRST => return Err(unsupported(api, Advapi32Case::OtherPredefinedKey)),
        _ => {}
    }
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Key(id, rights)) if ctx.dll().registry.node(id).is_some() => Ok(Some(Opened { id, rights })),
        Some(Object::Key(..)) => Err(unsupported(api, Advapi32Case::DeletedKeyHandle)),
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::Section(..) | Object::Desktop | Object::Station) | None => Ok(None),
    }
}

/// 値を扱えるキー (中身を全て知っているキー)。
///
/// # 契約
/// - 拒む: [`resolve`] の拒むハンドル、中身を全て知らない (Windows の持つ) キーなら `End`
/// - 後: キーの番号と権利。キーでないハンドルは `None`
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Advapi32>, &str, u32) -> Result<Option<Opened>, End>)]
fn known_key(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, key: u32) -> Result<Option<Opened>, End> {
    let Some(opened) = resolve(ctx, api, key)? else { return Ok(None) };
    match ctx.dll().registry.node(opened.id).ok_or(state("レジストリのキー"))?.known {
        Known::All => Ok(Some(opened)),
        Known::Names | Known::Partial => Err(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder)),
    }
}

impl Node {
    /// 名前の値の添字 (大文字と小文字を区別しない)。
    ///
    /// # 契約
    /// - 拒む: 一致する値が無ければ `None`
    /// - 後: 一致する値の添字
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &[u16]) -> Option<usize>)]
    fn value_index(&self, name: &[u16]) -> Option<usize> {
        let wanted = folded(name);
        self.values.iter().position(|value| folded(&value.name) == wanted)
    }

    /// 名前の値 (大文字と小文字を区別しない)。
    ///
    /// # 契約
    /// - 拒む: 一致する値が無ければ `None`
    /// - 後: 一致する値
    fn named(&self, name: &[u16]) -> Option<&Value> {
        self.value_index(name).and_then(|index| self.values.get(index))
    }
}

/// キーを開いたハンドルを作り、`*result` に書く。
///
/// # 契約
/// - 拒む: ハンドルの表が尽きた、書けない受け取り先なら `End`
/// - 後: キーを `access` の権利で指す新しいハンドルを `*result` に書く (NULL なら書かない)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, KeyId, u32, u32) -> Result<(), End>)]
fn hand_out(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, id: KeyId, access: u32, result: u32) -> Result<(), End> {
    let handle = ctx.parts().1.handles.insert(Object::Key(id, KeyRights::of(access))).ok_or(End::Limit(kome::Resource::Objects))?;
    put(ctx, api, result, handle.0)
}

/// 名前の先のキーを開いて `*result` にハンドルを書く (RegOpenKeyA・RegOpenKeyExA・RegOpenKeyExW の共通の後半)。
///
/// # 契約
/// - 拒む: [`walk`] の拒む名前、ハンドルの表が尽きた、書けない受け取り先なら `End`
/// - 後: キーがあれば `access` の権利の新しいハンドルを `*result` に書いて 0、無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND @test(sake::guests regopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, KeyId, &[u16], u32, u32) -> Result<Reply, End>)]
fn open_named(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, from: KeyId, name: &[u16], access: u32, result: u32) -> Result<Reply, End> {
    if let Some(id) = walk(&ctx.dll().registry, api, from, name, Spelling::Open)? {
        hand_out(ctx, api, id, access, result)?;
        Ok(Reply::Return(SUCCESS))
    } else {
        put(ctx, api, result, 0)?;
        Ok(Reply::Return(FILE_NOT_FOUND))
    }
}

/// 開き方の引数が扱うものか (RegOpenKeyExA と RegOpenKeyExW)。
///
/// # 契約
/// - 拒む: 0 でない options、WOW64 の見え方を選ぶ access なら `End`
/// - 後: 他は `Ok`
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&str, u32, u32) -> Result<(), End>)]
fn open_args(api: &'static str, options: u32, access: u32) -> Result<(), End> {
    if options != 0 {
        return Err(unsupported(api, Advapi32Case::NonzeroOptions));
    }
    if access & WOW64_VIEW != 0 {
        return Err(unsupported(api, Advapi32Case::Wow64KeyView));
    }
    Ok(())
}

/// # 契約
/// - 拒む: 0 でない options、WOW64 の見え方を選ぶ access、空の名前で予め決まったキーを開く、[`resolve`]・[`walk`] の拒む名前なら `End`
/// - 後: 名前の先のキーを開いて `*result` にハンドルを書き 0 (終わりの `\` と続いた `\\` は飛ばす)。無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND、キーでないハンドルは ERROR_INVALID_HANDLE、先頭が `\` の名前は `*result` を NULL にして ERROR_BAD_PATHNAME @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regslash::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_open_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, options, access, result): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegOpenKeyExA";
    open_args(API, options, access)?;
    let name = read_name(ctx, API, name)?;
    if name.is_empty() && key >= PREDEFINED_FIRST {
        return Err(unsupported(API, Advapi32Case::PredefinedKeyEmptyName));
    }
    let Some(Opened { id: from, .. }) = resolve(ctx, API, key)? else {
        put(ctx, API, result, 0)?;
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    // 先頭の `\` は、`\` だけの名前も含めて ERROR_BAD_PATHNAME で受け取り先を NULL にする (最後のエラーは変えない。
    // guest/regslash.golden の lead_*・slash_only・two_slashes)。
    if name.first() == Some(&BACKSLASH) {
        put(ctx, API, result, 0)?;
        return Ok(Reply::Return(BAD_PATHNAME));
    }
    open_named(ctx, API, from, &name, access, result)
}

/// `RegOpenKeyA(キー, 名前, 受け取り先)`。
///
/// # 契約
/// - 拒む: 予め決まったキーでないキーの空の名前 (Windows で測っていない)、[`resolve`]・[`walk`] の拒む名前なら `End`
/// - 後: 空か NULL の名前なら予め決まったキーのハンドルをそのまま `*result` に書いて 0 (guest/regopen.golden の open.null_name・open.empty_name・open.user_null)。他は名前の先のキーを開いて `*result` にハンドルを書き 0。無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND、キーでないハンドルは `*result` を NULL にして ERROR_INVALID_HANDLE (open.missing・open.bad_handle) @test(sake::guests regopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn reg_open_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, result): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegOpenKeyA";
    let name = read_name(ctx, API, name)?;
    let Some(Opened { id: from, .. }) = resolve(ctx, API, key)? else {
        put(ctx, API, result, 0)?;
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    if name.is_empty() {
        let Some(same) = empty_name_handle(key) else { return Err(unsupported(API, Advapi32Case::OpenedKeyEmptyName)) };
        put(ctx, API, result, same)?;
        return Ok(Reply::Return(SUCCESS));
    }
    open_named(ctx, API, from, &name, rights::MAXIMUM_ALLOWED, result)
}

/// 名前の並びの先のキーを、無ければ途中も作ってたどる。
///
/// # 契約
/// - 拒む: [`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の並びの先のキーと、作ったか
/// - 変える: registry
/// - 失敗: 変えうる registry — 途中までのキーを作った後で止まる
fn create_path(registry: &mut Registry, api: &'static str, from: KeyId, name: &[u16]) -> Result<(KeyId, bool), End> {
    let list = parts(api, name, Spelling::Strict)?;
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

/// RegCreateKeyExA と RegCreateKeyExW の引数 (名前は読んだもの)。
struct Create {
    key: u32,
    name: Vec<u16>,
    reserved: u32,
    /// クラスの名前を渡した (空でない)。
    classed: bool,
    options: u32,
    access: u32,
    security: u32,
    result: u32,
    disposition: u32,
}

/// 名前の先のキーを作って開く (RegCreateKeyExA と RegCreateKeyExW)。
///
/// # 契約
/// - 拒む: 0 でない reserved・options、クラスの名前、セキュリティ属性、WOW64 の見え方を選ぶ access、空の名前、[`resolve`]・[`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の先のキーを (無ければ途中も) 作って `access` の権利で開き、`*result` にハンドル、`*disposition` に REG_CREATED_NEW_KEY か REG_OPENED_EXISTING_KEY を書いて 0。キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
fn create_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, args: &Create) -> Result<Reply, End> {
    if args.reserved != 0 || args.options != 0 {
        return Err(unsupported(api, Advapi32Case::NonzeroReservedOrOptions));
    }
    if args.classed {
        return Err(unsupported(api, Advapi32Case::ClassName));
    }
    if args.security != 0 {
        return Err(unsupported(api, Advapi32Case::SecurityAttributes));
    }
    if args.access & WOW64_VIEW != 0 {
        return Err(unsupported(api, Advapi32Case::Wow64KeyView));
    }
    if args.name.is_empty() {
        return Err(unsupported(api, Advapi32Case::EmptyName));
    }
    let Some(Opened { id: from, .. }) = resolve(ctx, api, args.key)? else {
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    let (at, created) = create_path(&mut ctx.dll_mut().registry, api, from, &args.name)?;
    hand_out(ctx, api, at, args.access, args.result)?;
    put(ctx, api, args.disposition, if created { CREATED_NEW_KEY } else { OPENED_EXISTING_KEY })?;
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: [`create_key`] の拒む引数、読めない名前なら `End`
/// - 後: [`create_key`] の答え @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_create_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, reserved, class, options, access, security, result, disposition): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegCreateKeyExA";
    let classed = !read_name(ctx, API, class)?.is_empty();
    let name = read_name(ctx, API, name)?;
    create_key(ctx, API, &Create { key, name, reserved, classed, options, access, security, result, disposition })
}

/// # 契約
/// - 拒む: HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキーなら `End`
/// - 後: 予め決まったキーは何もせず 0。開いたキーのハンドルは閉じて 0。他は ERROR_INVALID_HANDLE (最後のエラーは変えない) @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32,)) -> Result<Reply, End>)]
fn reg_close_key(ctx: &mut Ctx<'_, '_, Advapi32>, (key,): (u32,)) -> Result<Reply, End> {
    const API: &str = "RegCloseKey";
    match key {
        HKEY_CURRENT_USER | HKEY_LOCAL_MACHINE => return Ok(Reply::Return(SUCCESS)),
        _ if key >= PREDEFINED_FIRST => return Err(unsupported(API, Advapi32Case::OtherPredefinedKey)),
        _ => {}
    }
    match ctx.core().handles.get(Handle(key)) {
        Some(Object::Key(..)) => {
            ctx.parts().1.handles.remove(Handle(key));
            Ok(Reply::Return(SUCCESS))
        }
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::Section(..) | Object::Desktop | Object::Station) | None => Ok(Reply::Return(INVALID_HANDLE)),
    }
}

/// REG_SZ の値を A 版で読むときの ANSI のバイト (0 で終わっていなければ 0 を足す)。
///
/// # 契約
/// - 拒む: ASCII でない文字があれば `End`
/// - 後: 各単位を 1 バイトにした列 (終わりが 0 でなければ 0 を足す)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u16]) -> Result<Vec<u8>, End>)]
fn ansi_of(api: &'static str, units: &[u16]) -> Result<Vec<u8>, End> {
    let mut bytes = Vec::with_capacity(units.len().saturating_add(1));
    for unit in units {
        bytes.push(u8::try_from(*unit).ok().filter(u8::is_ascii).ok_or(unsupported(api, Advapi32Case::NonAsciiStringValue))?);
    }
    if bytes.last() != Some(&0) {
        bytes.push(0);
    }
    Ok(bytes)
}

/// 長さをゲストの 32 ビットにする。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `End` (値は 32 ビットの長さで書いたので内部の不変条件の違反)
/// - 後: 長さ
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(usize) -> Result<u32, End>)]
fn len32(len: usize) -> Result<u32, End> {
    u32::try_from(len).map_err(|_| state("値の長さ"))
}

/// 読む値。
struct Answer {
    /// 値の種類 (REG_*)。
    kind: u32,
    /// 答える中身 (REG_SZ は 0 で終わる、A 版は ANSI、W 版は UTF-16)。
    bytes: Vec<u8>,
    /// 入れ物に入るなら `bytes` の前に同じ場所へ書くもの (A 版の REG_SZ の、0 で終わらせた UTF-16 のバイト)。
    under: Option<Vec<u8>>,
}

/// REG_SZ の UTF-16 のバイト (0 で終わっていなければ 0 を足す)。
///
/// # 契約
/// - 後: 単位の並びのバイト (終わりが 0 でなければ 0 を足す) @test(sake::guests regw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u16]) -> Vec<u8>)]
fn terminated(units: &[u16]) -> Vec<u8> {
    let mut bytes: Vec<u8> = crate::guest::le_bytes(units);
    if units.last() != Some(&0) {
        bytes.extend([0, 0]);
    }
    bytes
}

/// A 版で読む値の種類と中身。
///
/// # 契約
/// - 拒む: ASCII でない文字列の値なら `End`
/// - 後: 種類、A 版の中身、REG_SZ なら 0 で終わらせた UTF-16 のバイト
fn answer_of(api: &'static str, data: &Data) -> Result<Answer, End> {
    match data {
        Data::Text(units) => Ok(Answer { kind: REG_SZ, bytes: ansi_of(api, units)?, under: Some(terminated(units)) }),
        Data::Bytes(code, bytes) => Ok(Answer { kind: *code, bytes: bytes.clone(), under: None }),
    }
}

/// RegQueryValueExA と RegQueryValueExW の引数 (名前は読んだもの)。
struct Query {
    key: u32,
    name: Vec<u16>,
    reserved: u32,
    kind: u32,
    data: u32,
    size: u32,
}

/// 値を読む (RegQueryValueExA と RegQueryValueExW)。`answer` は値の中身を版ごとの形にする。
///
/// # 契約
/// - 拒む: reserved、大きさの無い受け取り先、[`known_key`] の拒むキー、KEY_QUERY_VALUE の無いハンドル、`answer` の拒む値、読めない・書けない引数なら `End`
/// - 後: 無い値は `*type` を 0 にして ERROR_FILE_NOT_FOUND。ある値は `*type` を書き、受け取り先が NULL なら `*size` に大きさを書いて 0。大きさが足りなければ `*size` に大きさを書いて ERROR_MORE_DATA。足りれば中身 ([`Answer::under`] が入れ物に入るならその上に) を書き `*size` に大きさを書いて 0 @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn query_value(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, args: &Query, answer: fn(&'static str, &Data) -> Result<Answer, End>) -> Result<Reply, End> {
    if args.reserved != 0 {
        return Err(unsupported(api, Advapi32Case::Reserved));
    }
    if args.data != 0 && args.size == 0 {
        return Err(unsupported(api, Advapi32Case::SizelessOut));
    }
    let Some(Opened { id, rights }) = known_key(ctx, api, args.key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.query() {
        return Err(unsupported(api, Advapi32Case::UnmeasuredKeyRights));
    }
    let node = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?;
    let Some(value) = node.named(&args.name) else {
        put(ctx, api, args.kind, 0)?;
        return Ok(Reply::Return(FILE_NOT_FOUND));
    };
    let Answer { kind, bytes, under } = answer(api, &value.data)?;
    put(ctx, api, args.kind, kind)?;
    let needed = len32(bytes.len())?;
    if args.size == 0 {
        return Ok(Reply::Return(SUCCESS));
    }
    if args.data == 0 {
        put(ctx, api, args.size, needed)?;
        return Ok(Reply::Return(SUCCESS));
    }
    let capacity = read_arg(ctx, api, args.size)?;
    if capacity < needed {
        put(ctx, api, args.size, needed)?;
        return Ok(Reply::Return(MORE_DATA));
    }
    if let Some(under) = under.filter(|under| len32(under.len()).is_ok_and(|len| len <= capacity)) {
        put_bytes(ctx, api, args.data, &under)?;
    }
    put_bytes(ctx, api, args.data, &bytes)?;
    put(ctx, api, args.size, needed)?;
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: [`query_value`] の拒む引数、ASCII でない文字列の値、読めない名前なら `End`
/// - 後: [`query_value`] の答え (REG_SZ は ANSI、入れ物が 0 で終わらせた UTF-16 以上ならその後ろに UTF-16 の残り) @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_query_value_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, reserved, kind, data, size): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegQueryValueExA";
    let name = read_name(ctx, API, name)?;
    query_value(ctx, API, &Query { key, name, reserved, kind, data, size }, answer_of)
}

/// A 版で書く REG_SZ の UTF-16 の単位。
///
/// # 契約
/// - 拒む: ASCII でない文字列なら `End`
/// - 後: 各バイトの単位
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u8]) -> Result<Vec<u16>, End>)]
fn ansi_text(api: &'static str, bytes: &[u8]) -> Result<Vec<u16>, End> {
    if bytes.is_ascii() { Ok(bytes.iter().map(|byte| u16::from(*byte)).collect()) } else { Err(unsupported(api, Advapi32Case::NonAsciiString)) }
}

/// 書く値の中身。`text` は REG_SZ のバイトを版ごとの読み方で UTF-16 の単位にする。
///
/// # 契約
/// - 拒む: REG_SZ・REG_DWORD・REG_BINARY 以外の種類、4 バイトでない REG_DWORD、`text` の拒む文字列なら `End`
/// - 後: 持つ形の中身
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, u32, Vec<u8>, fn(&str, &[u8]) -> Result<Vec<u16>, End>) -> Result<Data, End>)]
fn stored_of(api: &'static str, kind: u32, bytes: Vec<u8>, text: fn(&'static str, &[u8]) -> Result<Vec<u16>, End>) -> Result<Data, End> {
    match kind {
        REG_SZ => text(api, &bytes).map(Data::Text),
        REG_DWORD if bytes.len() != 4 => Err(unsupported(api, Advapi32Case::RegDwordNotFourBytes)),
        REG_DWORD | REG_BINARY => Ok(Data::Bytes(kind, bytes)),
        _ => Err(unsupported(api, Advapi32Case::OtherValueType)),
    }
}

/// RegSetValueExA と RegSetValueExW の引数 (名前は読んだもの)。
struct Store {
    key: u32,
    name: Vec<u16>,
    reserved: u32,
    kind: u32,
    data: u32,
    size: u32,
}

/// 値を書く (RegSetValueExA と RegSetValueExW)。
///
/// # 契約
/// - 拒む: reserved、[`stored_of`] の拒む値、[`known_key`] の拒むキー、読めない引数なら `End`
/// - 後: 値を (同じ名前があれば置き換えて) 書いて 0。KEY_SET_VALUE の無いハンドルは何も書かずに ERROR_ACCESS_DENIED (guest/regw.golden の set.readonly)、キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
fn store_value(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, args: Store, text: fn(&'static str, &[u8]) -> Result<Vec<u16>, End>) -> Result<Reply, End> {
    if args.reserved != 0 {
        return Err(unsupported(api, Advapi32Case::Reserved));
    }
    let mut bytes = vec![0u8; usize::try_from(args.size).map_err(|_| state("値の長さ"))?];
    abi::read_into(ctx.process(), ctx.env(), Va::new(args.data), &mut bytes).or_fault()?.map_err(|_| unsupported(api, Advapi32Case::UnreadableArgs))?;
    let stored = stored_of(api, args.kind, bytes, text)?;
    let Some(Opened { id, rights }) = known_key(ctx, api, args.key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.set() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    let node = ctx.dll_mut().registry.node_mut(id).ok_or(state("レジストリのキー"))?;
    match node.value_index(&args.name) {
        Some(index) => {
            if let Some(value) = node.values.get_mut(index) {
                value.data = stored;
            }
        }
        None => node.values.push(Value { name: args.name, data: stored }),
    }
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: [`store_value`] の拒む引数、ASCII でない文字列、読めない名前なら `End`
/// - 後: [`store_value`] の答え。REG_SZ は `size` バイトを UTF-16 にして持つ @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_set_value_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, reserved, kind, data, size): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegSetValueExA";
    let name = read_name(ctx, API, name)?;
    store_value(ctx, API, Store { key, name, reserved, kind, data, size }, ansi_text)
}

/// # 契約
/// - 拒む: [`resolve`] の拒むハンドルなら `End`
/// - 後: キーなら 0 (sake のレジストリはプロセスの中だけにある)、キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32,)) -> Result<Reply, End>)]
fn reg_flush_key(ctx: &mut Ctx<'_, '_, Advapi32>, (key,): (u32,)) -> Result<Reply, End> {
    match resolve(ctx, "RegFlushKey", key)? {
        Some(_) => Ok(Reply::Return(SUCCESS)),
        None => Ok(Reply::Return(INVALID_HANDLE)),
    }
}

/// A 版で答えるキーの名前のバイト (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: ASCII でない名前なら `End`
/// - 後: 各単位のバイト
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&str, &[u16]) -> Result<Vec<u8>, End>)]
fn ansi_name(api: &'static str, name: &[u16]) -> Result<Vec<u8>, End> {
    name.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii).ok_or(unsupported(api, Advapi32Case::NonAsciiName))).collect()
}

/// # 契約
/// - 拒む: reserved・クラス・時刻の受け取り先、[`known_key`] の拒むキー、KEY_ENUMERATE_SUB_KEYS の無いハンドル、ASCII でない子の名前、読めない・書けない引数なら `End`
/// - 後: 子が無ければ ERROR_NO_MORE_ITEMS。名前が入らなければ (0 を含めて `*len` 以下に) ERROR_MORE_DATA で何も書かない。入れば名前と 0 を書き、`*len` に名前の長さを書いて 0 @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_enum_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, index, name, len, reserved, class, class_len, time): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegEnumKeyExA";
    if reserved != 0 || class != 0 || class_len != 0 || time != 0 {
        return Err(unsupported(API, Advapi32Case::ReservedClassOrTimeOut));
    }
    let Some(Opened { id, rights }) = known_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.enumerate() {
        return Err(unsupported(API, Advapi32Case::UnmeasuredKeyRights));
    }
    let children = &ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?.children;
    let Some(child) = usize::try_from(index).ok().and_then(|index| children.values().nth(index)) else {
        return Ok(Reply::Return(NO_MORE_ITEMS));
    };
    let mut text = ansi_name(API, &ctx.dll().registry.node(*child).ok_or(state("レジストリの子のキー"))?.name)?;
    let capacity = read_arg(ctx, API, len)?;
    let length = len32(text.len())?;
    if capacity <= length {
        return Ok(Reply::Return(MORE_DATA));
    }
    text.push(0);
    put_bytes(ctx, API, name, &text)?;
    put(ctx, API, len, length)?;
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: reserved、[`known_key`] の拒むキー、KEY_QUERY_VALUE の無いハンドル、値のあるキー (値の並びを Windows で測っていない) なら `End`
/// - 後: 値の無いキーは ERROR_NO_MORE_ITEMS で何も書かない (guest/regopen.golden の d3d.values_end)。キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests regopen::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_enum_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, _index, _name, _len, reserved, _kind, _data, _size): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegEnumValueA";
    if reserved != 0 {
        return Err(unsupported(API, Advapi32Case::Reserved));
    }
    let Some(Opened { id, rights }) = known_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.query() {
        return Err(unsupported(API, Advapi32Case::UnmeasuredKeyRights));
    }
    let values = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?.values.len();
    value_listing(values).map(Reply::Return).ok_or(unsupported(API, Advapi32Case::UnmeasuredValueOrder))
}

/// 名前の先のキーを消す (RegDeleteKeyA と RegDeleteKeyW)。ハンドルの権利は問わない。
///
/// # 契約
/// - 拒む: 空の名前、[`resolve`]・[`walk`] の拒む名前、中身を全て知らないキーを消すなら `End`
/// - 後: 名前の先のキーが無ければ ERROR_FILE_NOT_FOUND、子があれば ERROR_ACCESS_DENIED。他は消して 0 (開いたハンドルは消したキーを指したまま)。キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32, &[u16]) -> Result<Reply, End>)]
fn delete_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, key: u32, name: &[u16]) -> Result<Reply, End> {
    if name.is_empty() {
        return Err(unsupported(api, Advapi32Case::EmptyName));
    }
    let Some(Opened { id: from, .. }) = resolve(ctx, api, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let Some(id) = walk(&ctx.dll().registry, api, from, name, Spelling::Strict)? else { return Ok(Reply::Return(FILE_NOT_FOUND)) };
    let node = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?;
    match node.known {
        Known::All => {}
        Known::Names | Known::Partial => return Err(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder)),
    }
    if !node.children.is_empty() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    ctx.dll_mut().registry.remove(id);
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: [`delete_key`] の拒む名前、読めない名前なら `End`
/// - 後: [`delete_key`] の答え @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32)) -> Result<Reply, End>)]
fn reg_delete_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegDeleteKeyA";
    let name = read_name(ctx, API, name)?;
    delete_key(ctx, API, key, &name)
}

/// # 契約
/// - 拒む: [`known_key`] の拒むキー、KEY_SET_VALUE の無いハンドル (Windows で測っていない)、読めない名前なら `End`
/// - 後: 値が無ければ ERROR_FILE_NOT_FOUND、あれば消して 0 @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32)) -> Result<Reply, End>)]
fn reg_delete_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegDeleteValueA";
    let name = read_name(ctx, API, name)?;
    let Some(Opened { id, rights }) = known_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.set() {
        return Err(unsupported(API, Advapi32Case::UnmeasuredKeyRights));
    }
    let node = ctx.dll_mut().registry.node_mut(id).ok_or(state("レジストリのキー"))?;
    let Some(index) = node.value_index(&name) else {
        return Ok(Reply::Return(FILE_NOT_FOUND));
    };
    node.values.remove(index);
    Ok(Reply::Return(SUCCESS))
}
