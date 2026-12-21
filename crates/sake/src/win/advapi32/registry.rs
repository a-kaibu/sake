//! レジストリ (advapi32 の `RegOpenKeyExA`・`RegCreateKeyExA`・`RegCloseKey`・`RegQueryValueExA`・
//! `RegSetValueExA`・`RegFlushKey`・`RegEnumKeyExA`・`RegDeleteKeyA`・`RegDeleteValueA`)。W 版 (guest/regw.golden) は同じキーの木を使う。値の関数は [`values`]。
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
pub(super) mod values;

use answers::empty_name_handle;
use names::{BACKSLASH, Spelling, child, parts, walk};
pub use rights::KeyRights;
use crate::win::cases::Advapi32Case;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use crate::win::api::{Api, api, unsupported};
use crate::win::handles::{Handle, Object};
use crate::win::{Reply, state};
use crate::win::ctx::Ctx;
use crate::win::kernel32::folders::Chars;
use crate::win::advapi32::Advapi32;
use crate::end::End;
use crate::guest::Va;

/// レジストリのキーの関数。
pub static APIS: [Api; 11] = [
    api!(Advapi32, "RegOpenKeyA", reg_open_key_a),
    api!(Advapi32, "RegOpenKeyExA", reg_open_key_ex_a),
    api!(Advapi32, "RegOpenKeyExW", reg_open_key_ex_w),
    api!(Advapi32, "RegCreateKeyExA", reg_create_key_ex_a),
    api!(Advapi32, "RegCreateKeyExW", reg_create_key_ex_w),
    api!(Advapi32, "RegCreateKeyW", reg_create_key_w),
    api!(Advapi32, "RegCloseKey", reg_close_key),
    api!(Advapi32, "RegFlushKey", reg_flush_key),
    api!(Advapi32, "RegEnumKeyExA", reg_enum_key_ex_a),
    api!(Advapi32, "RegDeleteKeyA", reg_delete_key_a),
    api!(Advapi32, "RegDeleteKeyW", reg_delete_key_w),
];

/// HKEY_CURRENT_USER
const HKEY_CURRENT_USER: u32 = 0x8000_0001;
/// HKEY_LOCAL_MACHINE
const HKEY_LOCAL_MACHINE: u32 = 0x8000_0002;
/// KEY_WOW64_32KEY と KEY_WOW64_64KEY
const WOW64_VIEW: u32 = 0x300;
/// 予め決まったキーの範囲の始め (HKEY_CLASSES_ROOT)。
const PREDEFINED_FIRST: u32 = 0x8000_0000;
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
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&str) -> Vec<u16>)]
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
    ///
    /// 篩型で絞らない: 名前はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, KeyId, &[u16], Known) -> KeyId)]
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

/// ゲストの 0 で終わる A 版か W 版の名前 (NULL は空)。
///
/// # 契約
/// - 拒む: 読めない、255 文字 (A 版はバイト) を超える名前、A 版の ASCII でない名前なら `End`
/// - 後: 名前の UTF-16 の単位 (NULL なら空) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, u32) -> Result<Vec<u16>, End>)]
fn read_name(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, addr: u32) -> Result<Vec<u16>, End> {
    if addr == 0 {
        return Ok(Vec::new());
    }
    let too_long = unsupported(api, Advapi32Case::NameOver255);
    match chars {
        Chars::Ansi => {
            let bytes = abi::read_name(ctx.process(), ctx.env(), Va::new(addr), MAX_NAME, too_long).or_unsupported(api, Advapi32Case::UnreadableName)?;
            if bytes.is_ascii() { Ok(bytes.into_iter().map(u16::from).collect()) } else { Err(unsupported(api, Advapi32Case::NonAsciiName)) }
        }
        Chars::Wide => {
            let name = abi::read_wide(ctx.process(), ctx.env(), Va::new(addr), MAX_NAME.saturating_add(1)).or_unsupported(api, Advapi32Case::UnreadableName)?;
            Ok(name.ok_or(too_long)?.into_units())
        }
    }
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
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::Section(..) | Object::Snapshot(_) | Object::Desktop | Object::Station) | None => Ok(None),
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
    ///
    /// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
    #[flux_rs::spec(fn(&Self, &[u16]) -> Option<&Value>)]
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

/// 予め決まったキーを空の名前で開くか作るときの答え: そのハンドルをそのまま `*result` に書く。
///
/// # 契約
/// - 拒む: 書けない受け取り先なら `End`
/// - 後: 空の名前で、`key` が予め決まったキーなら、そのハンドルを `*result` に書いて 0。他は `None` で何もしない (guest/regw.golden の open.root.null・create.empty) @test(sake::guests regw::the_default_host_matches_windows) @test(sake::guests regopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32, &[u16], u32) -> Result<Option<Reply>, End>)]
fn same_root(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, key: u32, name: &[u16], result: u32) -> Result<Option<Reply>, End> {
    let Some(same) = empty_name_handle(key).filter(|_| name.is_empty()) else { return Ok(None) };
    put(ctx, api, result, same)?;
    Ok(Some(Reply::Return(SUCCESS)))
}

/// RegOpenKeyExA と RegOpenKeyExW。
///
/// # 契約
/// - 拒む: 0 でない options、WOW64 の見え方を選ぶ access、A 版で空の名前で予め決まったキーを開く、W 版の先頭が `\` の名前 (どちらも Windows で測っていない)、[`resolve`]・[`walk`] の拒む名前なら `End`
/// - 後: 名前の先のキーを `access` の権利で開いて `*result` にハンドルを書き 0 (終わりの `\` と続いた `\\` は飛ばす。空か NULL の名前は、予め決まったキーならそのハンドルをそのまま、開いたキーなら同じキーの新しいハンドル)。無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND、キーでないハンドルは `*result` を NULL にして ERROR_INVALID_HANDLE、先頭が `\` の名前は `*result` を NULL にして ERROR_BAD_PATHNAME @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regslash::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn open_key_ex(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, options, access, result): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if options != 0 {
        return Err(unsupported(api, Advapi32Case::NonzeroOptions));
    }
    if access & WOW64_VIEW != 0 {
        return Err(unsupported(api, Advapi32Case::Wow64KeyView));
    }
    let name = read_name(ctx, api, chars, name)?;
    if chars == Chars::Ansi && name.is_empty() && key >= PREDEFINED_FIRST {
        return Err(unsupported(api, Advapi32Case::PredefinedKeyEmptyName));
    }
    let Some(Opened { id: from, .. }) = resolve(ctx, api, key)? else {
        put(ctx, api, result, 0)?;
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    if let Some(reply) = same_root(ctx, api, key, &name, result)? {
        return Ok(reply);
    }
    // 先頭の `\` は、`\` だけの名前も含めて ERROR_BAD_PATHNAME で受け取り先を NULL にする (最後のエラーは変えない。
    // guest/regslash.golden の lead_*・slash_only・two_slashes)。W 版は測っていないので `walk` が止める。
    if chars == Chars::Ansi && name.first() == Some(&BACKSLASH) {
        put(ctx, api, result, 0)?;
        return Ok(Reply::Return(BAD_PATHNAME));
    }
    open_named(ctx, api, from, &name, access, result)
}

/// # 契約
/// - 拒む: [`open_key_ex`] の拒むもの
/// - 後: [`open_key_ex`] の A 版の答え @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regslash::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_open_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    open_key_ex(ctx, "RegOpenKeyExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`open_key_ex`] の拒むもの
/// - 後: [`open_key_ex`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_open_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    open_key_ex(ctx, "RegOpenKeyExW", Chars::Wide, args)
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
    let name = read_name(ctx, API, Chars::Ansi, name)?;
    let Some(opened) = resolve(ctx, API, key)? else {
        put(ctx, API, result, 0)?;
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    if let Some(reply) = same_root(ctx, API, key, &name, result)? {
        return Ok(reply);
    }
    if name.is_empty() {
        return Err(unsupported(API, Advapi32Case::OpenedKeyEmptyName));
    }
    open_named(ctx, API, opened.id, &name, rights::MAXIMUM_ALLOWED, result)
}

/// 名前の並びの先のキーを、無ければ途中も作ってたどる。
///
/// # 契約
/// - 拒む: [`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の並びの先のキーと、作ったか
/// - 変える: registry
/// - 失敗: 変えうる registry — 途中までのキーを作った後で止まる
///
/// 篩型で絞らない: 名前はどの長さでも (区切って写すだけ)
#[flux_rs::spec(fn(&mut Registry, &str, KeyId, &[u16]) -> Result<(KeyId, bool), End>)]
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

/// RegCreateKeyExA と RegCreateKeyExW。
///
/// # 契約
/// - 拒む: 0 でない reserved・options、クラスの名前、セキュリティ属性、WOW64 の見え方を選ぶ access、空の名前、[`resolve`]・[`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の先のキーを (無ければ途中も) 作って `access` の権利で開き、`*result` にハンドル、`*disposition` に REG_CREATED_NEW_KEY か REG_OPENED_EXISTING_KEY を書いて 0。キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_key_ex(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, reserved, class, options, access, security, result, disposition): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if reserved != 0 || options != 0 {
        return Err(unsupported(api, Advapi32Case::NonzeroReservedOrOptions));
    }
    if !read_name(ctx, api, chars, class)?.is_empty() {
        return Err(unsupported(api, Advapi32Case::ClassName));
    }
    if security != 0 {
        return Err(unsupported(api, Advapi32Case::SecurityAttributes));
    }
    if access & WOW64_VIEW != 0 {
        return Err(unsupported(api, Advapi32Case::Wow64KeyView));
    }
    let name = read_name(ctx, api, chars, name)?;
    if name.is_empty() {
        return Err(unsupported(api, Advapi32Case::EmptyName));
    }
    let Some(Opened { id: from, .. }) = resolve(ctx, api, key)? else {
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    let (at, created) = create_path(&mut ctx.dll_mut().registry, api, from, &name)?;
    hand_out(ctx, api, at, access, result)?;
    put(ctx, api, disposition, if created { CREATED_NEW_KEY } else { OPENED_EXISTING_KEY })?;
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: [`create_key_ex`] の拒むもの
/// - 後: [`create_key_ex`] の A 版の答え @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_create_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    create_key_ex(ctx, "RegCreateKeyExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`create_key_ex`] の拒むもの
/// - 後: [`create_key_ex`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_create_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    create_key_ex(ctx, "RegCreateKeyExW", Chars::Wide, args)
}

/// `RegCreateKeyW(キー, 名前, 受け取り先)`。
///
/// # 契約
/// - 拒む: 開いたキーの空の名前、キーでないハンドル (どちらも Windows で測っていない)、[`resolve`]・[`create_path`] の拒む名前なら `End`
/// - 後: 名前の先のキーを (無ければ途中も) 作って全ての権利で開き、`*result` にハンドルを書いて 0。空か NULL の名前は予め決まったキーのハンドルをそのまま書く (create.empty) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn reg_create_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, result): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegCreateKeyW";
    let name = read_name(ctx, API, Chars::Wide, name)?;
    let opened = resolve(ctx, API, key)?.ok_or(unsupported(API, Advapi32Case::CreateUnderNoKey))?;
    if let Some(reply) = same_root(ctx, API, key, &name, result)? {
        return Ok(reply);
    }
    if name.is_empty() {
        return Err(unsupported(API, Advapi32Case::OpenedKeyEmptyName));
    }
    let (at, _) = create_path(&mut ctx.dll_mut().registry, API, opened.id, &name)?;
    hand_out(ctx, API, at, rights::MAXIMUM_ALLOWED, result)?;
    Ok(Reply::Return(SUCCESS))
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
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::Section(..) | Object::Snapshot(_) | Object::Desktop | Object::Station) | None => Ok(Reply::Return(INVALID_HANDLE)),
    }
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

/// 名前の先のキーを消す (RegDeleteKeyA と RegDeleteKeyW)。ハンドルの権利は問わない。
///
/// # 契約
/// - 拒む: 空の名前、[`resolve`]・[`walk`] の拒む名前、中身を全て知らないキーを消すなら `End`
/// - 後: 名前の先のキーが無ければ ERROR_FILE_NOT_FOUND、子があれば ERROR_ACCESS_DENIED。他は消して 0 (開いたハンドルは消したキーを指したまま)。キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (u32, u32)) -> Result<Reply, End>)]
fn delete_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name): (u32, u32)) -> Result<Reply, End> {
    let name = read_name(ctx, api, chars, name)?;
    if name.is_empty() {
        return Err(unsupported(api, Advapi32Case::EmptyName));
    }
    let Some(Opened { id: from, .. }) = resolve(ctx, api, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let Some(id) = walk(&ctx.dll().registry, api, from, &name, Spelling::Strict)? else { return Ok(Reply::Return(FILE_NOT_FOUND)) };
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
/// - 拒む: [`delete_key`] の拒む名前なら `End`
/// - 後: [`delete_key`] の A 版の答え @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32)) -> Result<Reply, End>)]
fn reg_delete_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (u32, u32)) -> Result<Reply, End> {
    delete_key(ctx, "RegDeleteKeyA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`delete_key`] の拒む名前なら `End`
/// - 後: [`delete_key`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32)) -> Result<Reply, End>)]
fn reg_delete_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (u32, u32)) -> Result<Reply, End> {
    delete_key(ctx, "RegDeleteKeyW", Chars::Wide, args)
}
