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

mod answers;
mod names;
#[cfg(kani)]
mod proofs;
mod tree;
mod windows;

use self::answers::{Answer, answer_of, KEY_WOW64_32KEY, KEY_WOW64_64KEY, View, Delivery, Listing, delivery, empty_name_handle, value_listing, view_of};
use self::names::{Spelling, child, parts, walk};
pub use self::tree::KeyId;
pub(in crate::win) use self::tree::Registry;
use self::tree::{Data, Known, MACHINE_ROOT, MACHINE_ROOT_64, Node, TextKind, USER_ROOT, Value, folded};
use crate::win::cases::Advapi32Case;
use crate::win::abi::{self, Guest};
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
/// 予め決まったキーの範囲の始め (HKEY_CLASSES_ROOT)。
const PREDEFINED_FIRST: u32 = 0x8000_0000;
/// REG_SZ
const REG_SZ: u32 = 1;
/// REG_EXPAND_SZ
const REG_EXPAND_SZ: u32 = 2;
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
const ACCESS_DENIED: u32 = 5;
const INVALID_HANDLE: u32 = 6;
const INVALID_PARAMETER: u32 = 87;
const MORE_DATA: u32 = 234;
const NO_MORE_ITEMS: u32 = 259;
/// ERROR_BAD_PATHNAME: 先頭が `\` の名前を RegOpenKeyExA で開く (guest/regslash.golden)。
const BAD_PATHNAME: u32 = 161;

/// ゲストの 0 で終わる名前 (NULL は空)。
///
/// # 契約
/// - 拒む: 読めない、255 バイトを超える、ASCII でない名前なら `End`
/// - 後: 名前 (NULL なら空)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32) -> Result<String, End>)]
fn read_name(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, addr: u32) -> Result<String, End> {
    if addr == 0 {
        return Ok(String::new());
    }
    let bytes = abi::read_name(ctx.process(), ctx.env(), Va::new(addr), MAX_NAME, unsupported(api, Advapi32Case::NameOver255Bytes)).or_unsupported(api, Advapi32Case::UnreadableName)?;
    match String::from_utf8(bytes) {
        Ok(text) if text.is_ascii() => Ok(text),
        Ok(_) | Err(_) => Err(unsupported(api, Advapi32Case::NonAsciiName)),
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

/// ハンドルのキー。
///
/// # 契約
/// - 拒む: HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキー、消したキーのハンドルなら `End`
/// - 後: 木を初めて使うなら作って、キーの番号。開いていないハンドルとキーでないハンドルは `None`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 初めて使う木を作った後で断る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32) -> Result<Option<KeyId>, End>)]
fn resolve(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, handle: u32) -> Result<Option<KeyId>, End> {
    ctx.dll_mut().registry.prepare();
    match handle {
        HKEY_CURRENT_USER => return Ok(Some(USER_ROOT)),
        HKEY_LOCAL_MACHINE => return Ok(Some(MACHINE_ROOT)),
        _ if handle >= PREDEFINED_FIRST => return Err(unsupported(api, Advapi32Case::OtherPredefinedKey)),
        _ => {}
    }
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Key(id)) if ctx.dll().registry.node(id).is_some() => Ok(Some(id)),
        Some(Object::Key(_)) => Err(unsupported(api, Advapi32Case::DeletedKeyHandle)),
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_)) | None => Ok(None),
    }
}

/// 値を扱えるキー (中身を全て知っているキー)。
///
/// # 契約
/// - 拒む: [`resolve`] の拒むハンドル、中身を全て知らない (Windows の持つ) キーなら `End`
/// - 後: キーの番号。キーでないハンドルは `None`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 初めて使う木を作った後で断る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32) -> Result<Option<KeyId>, End>)]
fn known_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, key: u32) -> Result<Option<KeyId>, End> {
    let Some(id) = resolve(ctx, api, key)? else { return Ok(None) };
    match ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?.known {
        Known::All => Ok(Some(id)),
        Known::Values | Known::Names | Known::Partial | Known::Installed => Err(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder)),
    }
}

/// 値を読めるキー (値の全てを知っているキー)。
///
/// # 契約
/// - 拒む: [`resolve`] の拒むハンドル、値を知らない (Windows の持つ) キーなら `End`
/// - 後: キーの番号。キーでないハンドルは `None`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 初めて使う木を作った後で断る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32) -> Result<Option<KeyId>, End>)]
fn readable_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, key: u32) -> Result<Option<KeyId>, End> {
    let Some(id) = resolve(ctx, api, key)? else { return Ok(None) };
    match ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?.known {
        Known::All | Known::Values => Ok(Some(id)),
        Known::Names | Known::Partial | Known::Installed => Err(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder)),
    }
}

/// 確かめたキー `id` (書き換えられる形)。
///
/// # 契約
/// - 拒む: キーが無ければ内部の不変条件の違反
/// - 後: キーを書き換えられる形で返す (自らは変えない)
/// - 変える: advapi
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Advapi32, KeyId) -> Result<&mut Node, End>)]
fn found_node(advapi: &mut Advapi32, id: KeyId) -> Result<&mut Node, End> {
    advapi.registry.node_mut(id).ok_or(state("レジストリのキー"))
}

/// キーを開いたハンドルを作り、`*result` に書く。
///
/// # 契約
/// - 拒む: ハンドルの表が尽きた、書けない受け取り先なら `End`
/// - 後: キーを指す新しいハンドルを `*result` に書く (NULL なら書かない)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, KeyId, u32) -> Result<(), End>)]
fn hand_out(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, id: KeyId, result: u32) -> Result<(), End> {
    let handle = ctx.parts().1.handles.insert(Object::Key(id)).ok_or(End::Limit(kome::Resource::Objects))?;
    put(ctx, api, result, handle.0)
}

/// 名前の先のキーを開いて `*result` にハンドルを書く (RegOpenKeyA と RegOpenKeyExA の共通の後半)。
///
/// # 契約
/// - 拒む: [`walk`] の拒む名前、ハンドルの表が尽きた、書けない受け取り先なら `End`
/// - 後: キーがあれば新しいハンドルを `*result` に書いて 0、無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND @test(sake::guests regopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, KeyId, &str, u32) -> Result<Reply, End>)]
fn open_named(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, from: KeyId, name: &str, result: u32) -> Result<Reply, End> {
    if let Some(id) = walk(&ctx.dll().registry, api, from, name, Spelling::Open)? {
        hand_out(ctx, api, id, result)?;
        Ok(Reply::Return(SUCCESS))
    } else {
        put(ctx, api, result, 0)?;
        Ok(Reply::Return(FILE_NOT_FOUND))
    }
}

/// # 契約
/// - 拒む: 0 でない options、[`view_of`] の拒む WOW64 の見え方、空の名前で予め決まったキーを開く、[`resolve`]・[`walk`] の拒む名前なら `End`
/// - 後: 名前の先のキーを開いて `*result` にハンドルを書き 0 (終わりの `\` と続いた `\\` は飛ばす)。無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND、キーでないハンドルは ERROR_INVALID_HANDLE、先頭が `\` の名前は `*result` を NULL にして ERROR_BAD_PATHNAME、KEY_WOW64_64KEY と KEY_WOW64_32KEY の両方は `*result` を NULL にして ERROR_INVALID_PARAMETER @test(sake::guests wincurver::the_default_host_matches_windows) @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regslash::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_open_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, options, access, result): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegOpenKeyExA";
    if options != 0 {
        return Err(unsupported(API, Advapi32Case::NonzeroOptions));
    }
    let Some(view) = view_of(key, access) else { return Err(unsupported(API, Advapi32Case::Wow64KeyView)) };
    let name = read_name(ctx, API, name)?;
    if name.is_empty() && key >= PREDEFINED_FIRST {
        return Err(unsupported(API, Advapi32Case::PredefinedKeyEmptyName));
    }
    let Some(from) = resolve(ctx, API, key)? else {
        put(ctx, API, result, 0)?;
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    // 先頭の `\` は、`\` だけの名前も含めて ERROR_BAD_PATHNAME で受け取り先を NULL にする (最後のエラーは変えない。
    // guest/regslash.golden の lead_*・slash_only・two_slashes)。
    if name.starts_with('\\') {
        put(ctx, API, result, 0)?;
        return Ok(Reply::Return(BAD_PATHNAME));
    }
    let from = match view {
        View::Own => from,
        View::Machine64 => MACHINE_ROOT_64,
        // 両方の印は受け取り先を NULL にして ERROR_INVALID_PARAMETER (最後のエラーは変えない。guest/wincurver.golden)。
        View::Both => {
            put(ctx, API, result, 0)?;
            return Ok(Reply::Return(INVALID_PARAMETER));
        }
    };
    open_named(ctx, API, from, &name, result)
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
    let Some(from) = resolve(ctx, API, key)? else {
        put(ctx, API, result, 0)?;
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    if name.is_empty() {
        let Some(same) = empty_name_handle(key) else { return Err(unsupported(API, Advapi32Case::OpenedKeyEmptyName)) };
        put(ctx, API, result, same)?;
        return Ok(Reply::Return(SUCCESS));
    }
    open_named(ctx, API, from, &name, result)
}

/// 名前の並びの先のキーを、無ければ途中も作ってたどる。
///
/// # 契約
/// - 拒む: [`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の並びの先のキーと、作ったか
/// - 変える: registry
/// - 失敗: 変えうる registry — 途中までのキーを作った後で止まる
fn create_path(registry: &mut Registry, api: &'static str, from: KeyId, name: &str) -> Result<(KeyId, bool), End> {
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

/// # 契約
/// - 拒む: 0 でない reserved・options、クラスの名前、セキュリティ属性、WOW64 の見え方を選ぶ access、空の名前、[`resolve`]・[`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の先のキーを (無ければ途中も) 作って開き、`*result` にハンドル、`*disposition` に REG_CREATED_NEW_KEY か REG_OPENED_EXISTING_KEY を書いて 0 @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_create_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, reserved, class, options, access, security, result, disposition): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegCreateKeyExA";
    if reserved != 0 || options != 0 {
        return Err(unsupported(API, Advapi32Case::NonzeroReservedOrOptions));
    }
    let class_name = read_name(ctx, API, class)?;
    if !class_name.is_empty() {
        return Err(unsupported(API, Advapi32Case::ClassName));
    }
    if security != 0 {
        return Err(unsupported(API, Advapi32Case::SecurityAttributes));
    }
    if access & (KEY_WOW64_64KEY | KEY_WOW64_32KEY) != 0 {
        return Err(unsupported(API, Advapi32Case::Wow64KeyView));
    }
    let name = read_name(ctx, API, name)?;
    if name.is_empty() {
        return Err(unsupported(API, Advapi32Case::EmptyName));
    }
    let Some(from) = resolve(ctx, API, key)? else {
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    let (at, created) = create_path(&mut ctx.dll_mut().registry, API, from, &name)?;
    hand_out(ctx, API, at, result)?;
    put(ctx, API, disposition, if created { CREATED_NEW_KEY } else { OPENED_EXISTING_KEY })?;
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
        Some(Object::Key(_)) => {
            ctx.parts().1.handles.remove(Handle(key));
            Ok(Reply::Return(SUCCESS))
        }
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_)) | None => Ok(Reply::Return(INVALID_HANDLE)),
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
/// - 拒む: reserved、大きさの無い受け取り先、[`resolve`] の拒むハンドル、[`readable_key`] の拒むキーの知らない値、ASCII でない文字列の値、読めない・書けない引数なら `End`
/// - 後: 無い値は `*type` を 0 にして (受け取り先が NULL なら `*size` も 0 にして) ERROR_FILE_NOT_FOUND。ある値は `*type` を書き、受け取り先が NULL なら `*size` に大きさを書いて 0。大きさが足りなければ `*size` に大きさを書いて ERROR_MORE_DATA。足りれば中身 (文字列は ANSI、入れ物が 0 で終わらせた UTF-16 以上ならその後ろに UTF-16 の残り) を書き `*size` に大きさを書いて 0 @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_query_value_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, reserved, kind, data, size): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegQueryValueExA";
    if reserved != 0 {
        return Err(unsupported(API, Advapi32Case::Reserved));
    }
    if data != 0 && size == 0 {
        return Err(unsupported(API, Advapi32Case::SizelessOut));
    }
    let name = read_name(ctx, API, name)?;
    let Some(id) = resolve(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let node = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?;
    let Some(value) = node.named(&name) else {
        // 値の全てを知らないキーの、測っていない値は無いとは答えない。
        if !node.absent.iter().any(|absent| absent.eq_ignore_ascii_case(&name)) {
            readable_key(ctx, API, key)?;
        }
        put(ctx, API, kind, 0)?;
        if data == 0 {
            put(ctx, API, size, 0)?;
        }
        return Ok(Reply::Return(FILE_NOT_FOUND));
    };
    let Answer { kind: type_code, bytes: answer, wide } = answer_of(API, &value.data)?;
    put(ctx, API, kind, type_code)?;
    let needed = len32(answer.len())?;
    let capacity = if data == 0 { 0 } else { read_arg(ctx, API, size)? };
    match delivery(size, data, capacity, needed) {
        Delivery::Kind => return Ok(Reply::Return(SUCCESS)),
        Delivery::Size => {
            put(ctx, API, size, needed)?;
            return Ok(Reply::Return(SUCCESS));
        }
        Delivery::More => {
            put(ctx, API, size, needed)?;
            return Ok(Reply::Return(MORE_DATA));
        }
        Delivery::Contents => {}
    }
    if let Some(wide) = wide.filter(|wide| len32(wide.len()).is_ok_and(|len| len <= capacity)) {
        put_bytes(ctx, API, data, &wide)?;
    }
    put_bytes(ctx, API, data, &answer)?;
    put(ctx, API, size, needed)?;
    Ok(Reply::Return(SUCCESS))
}

/// A 版で書く値の中身。
///
/// # 契約
/// - 拒む: REG_SZ・REG_DWORD・REG_BINARY 以外の種類、4 バイトでない REG_DWORD、ASCII でない文字列なら `End`
/// - 後: 持つ形の中身 (REG_SZ は各バイトを UTF-16 の単位にする)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, u32, Vec<u8>) -> Result<Data, End>)]
fn stored_of(api: &'static str, kind: u32, bytes: Vec<u8>) -> Result<Data, End> {
    match kind {
        REG_SZ if bytes.is_ascii() => Ok(Data::Text(TextKind::Plain, bytes.iter().map(|byte| u16::from(*byte)).collect())),
        REG_SZ => Err(unsupported(api, Advapi32Case::NonAsciiString)),
        REG_DWORD if bytes.len() != 4 => Err(unsupported(api, Advapi32Case::RegDwordNotFourBytes)),
        REG_DWORD | REG_BINARY => Ok(Data::Bytes(kind, bytes)),
        _ => Err(unsupported(api, Advapi32Case::OtherValueType)),
    }
}

/// # 契約
/// - 拒む: reserved、[`stored_of`] の拒む値、[`known_key`] の拒むキー、読めない引数なら `End`
/// - 後: 値を (同じ名前があれば置き換えて) 書いて 0。REG_SZ は `size` バイトを UTF-16 にして持つ @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_set_value_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, reserved, kind, data, size): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegSetValueExA";
    if reserved != 0 {
        return Err(unsupported(API, Advapi32Case::Reserved));
    }
    let name = read_name(ctx, API, name)?;
    let mut bytes = vec![0u8; usize::try_from(size).map_err(|_| state("値の長さ"))?];
    abi::read_into(ctx.process(), ctx.env(), Va::new(data), &mut bytes).or_fault()?.map_err(|_| unsupported(API, Advapi32Case::UnreadableArgs))?;
    let stored = stored_of(API, kind, bytes)?;
    let Some(id) = known_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let node = found_node(ctx.dll_mut(), id)?;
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
/// - 拒む: [`resolve`] の拒むハンドルなら `End`
/// - 後: キーなら 0 (sake のレジストリはプロセスの中だけにある)、キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 初めて使う木を作った後で断る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32,)) -> Result<Reply, End>)]
fn reg_flush_key(ctx: &mut Ctx<'_, '_, Advapi32>, (key,): (u32,)) -> Result<Reply, End> {
    match resolve(ctx, "RegFlushKey", key)? {
        Some(_) => Ok(Reply::Return(SUCCESS)),
        None => Ok(Reply::Return(INVALID_HANDLE)),
    }
}

/// # 契約
/// - 拒む: reserved・クラス・時刻の受け取り先、[`known_key`] の拒むキー、読めない・書けない引数なら `End`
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
    let Some(id) = known_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let children = &ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?.children;
    let Some(child) = usize::try_from(index).ok().and_then(|index| children.values().nth(index)) else {
        return Ok(Reply::Return(NO_MORE_ITEMS));
    };
    let mut text = ctx.dll().registry.node(*child).ok_or(state("レジストリの子のキー"))?.name.clone().into_bytes();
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
/// - 拒む: reserved、[`readable_key`] の拒むキー、並びを測っていない (ゲストの作った) 値のあるキー、名前か中身の入らない入れ物、ASCII でない文字列の値、読めない・書けない引数なら `End`
/// - 後: 値が無いか番号が値の数以上なら ERROR_NO_MORE_ITEMS で何も書かない (guest/regopen.golden の d3d.values_end)。あれば名前と 0、`*len` に名前の長さ、種類、中身 (RegQueryValueExA と同じ) とその大きさを書いて 0。キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests regopen::the_default_host_matches_windows) @test(sake::guests wincurver::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_enum_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, index, name, len, reserved, kind, data, size): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegEnumValueA";
    if reserved != 0 {
        return Err(unsupported(API, Advapi32Case::Reserved));
    }
    let Some(id) = readable_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let node = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?;
    let ordered = node.known == Known::Values;
    match value_listing(len32(node.values.len())?, index, ordered) {
        Listing::Value => {}
        Listing::End => return Ok(Reply::Return(NO_MORE_ITEMS)),
        Listing::Unordered => return Err(unsupported(API, Advapi32Case::UnmeasuredValueOrder)),
    }
    let value = node.values.get(usize::try_from(index).map_err(|_| state("値の番号"))?).ok_or(state("値の番号"))?;
    let Answer { kind: type_code, bytes, wide } = answer_of(API, &value.data)?;
    let mut text = value.name.clone().into_bytes();
    let length = len32(text.len())?;
    text.push(0);
    if name == 0 || len == 0 || data == 0 || size == 0 {
        return Err(unsupported(API, Advapi32Case::EnumValueReceivers));
    }
    let needed = len32(wide.as_ref().map_or(bytes.len(), Vec::len))?;
    if read_arg(ctx, API, len)? <= length || read_arg(ctx, API, size)? < needed {
        return Err(unsupported(API, Advapi32Case::EnumValueReceivers));
    }
    put_bytes(ctx, API, name, &text)?;
    put(ctx, API, len, length)?;
    put(ctx, API, kind, type_code)?;
    if let Some(wide) = wide {
        put_bytes(ctx, API, data, &wide)?;
    }
    put_bytes(ctx, API, data, &bytes)?;
    put(ctx, API, size, len32(bytes.len())?)?;
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: 空の名前、[`resolve`]・[`walk`] の拒む名前、中身を全て知らないキーを消すなら `End`
/// - 後: 名前の先のキーが無ければ ERROR_FILE_NOT_FOUND、子があれば ERROR_ACCESS_DENIED。他は消して 0 (開いたハンドルは消したキーを指したまま) @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32)) -> Result<Reply, End>)]
fn reg_delete_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegDeleteKeyA";
    let name = read_name(ctx, API, name)?;
    if name.is_empty() {
        return Err(unsupported(API, Advapi32Case::EmptyName));
    }
    let Some(from) = resolve(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let Some(id) = walk(&ctx.dll().registry, API, from, &name, Spelling::Strict)? else { return Ok(Reply::Return(FILE_NOT_FOUND)) };
    let node = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?;
    match node.known {
        Known::All => {}
        Known::Values | Known::Names | Known::Partial | Known::Installed => return Err(unsupported(API, Advapi32Case::WindowsKeyValuesAndOrder)),
    }
    if !node.children.is_empty() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    ctx.dll_mut().registry.remove(id);
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: [`known_key`] の拒むキー、読めない名前なら `End`
/// - 後: 値が無ければ ERROR_FILE_NOT_FOUND、あれば消して 0 @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32)) -> Result<Reply, End>)]
fn reg_delete_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegDeleteValueA";
    let name = read_name(ctx, API, name)?;
    let Some(id) = known_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let node = found_node(ctx.dll_mut(), id)?;
    let Some(index) = node.value_index(&name) else {
        return Ok(Reply::Return(FILE_NOT_FOUND));
    };
    node.values.remove(index);
    Ok(Reply::Return(SUCCESS))
}
