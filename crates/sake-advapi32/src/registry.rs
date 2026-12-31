//! レジストリ (advapi32 の `RegOpenKeyExA`・`RegCreateKeyExA`・`RegCloseKey`・`RegQueryValueExA`・
//! `RegSetValueExA`・`RegFlushKey`・`RegEnumKeyExA`・`RegDeleteKeyA`・`RegDeleteValueA` と、その仲間)。W 版 (guest/regw.golden) は同じキーの木を使う。値の関数は [`values`]。
//!
//! sake のレジストリはプロセスごとに初めの形から始まる (毎回はじめて動かす利用者の Windows)。初めの形は
//! CI の Windows 実機 (guest/registry.golden) で測った:
//!
//! - HKEY_CURRENT_USER と HKEY_LOCAL_MACHINE (32 ビットのプロセスから見たもの) の Software の下には、
//!   Windows や入れたソフトの会社のキーがある ([`tree`]、CI の実機で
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
mod create;
mod delete;
pub(super) mod get;
pub(super) mod info;
pub(super) mod listing;
mod names;
mod open;
mod pending;
mod processor;
#[cfg(kani)]
mod proofs;
mod tree;
pub(super) mod values;

pub(crate) use pending::ENTRY as PENDING_ENTRY;
mod windows;

use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, state};
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{AccessMask, Hkey};
use sake::win::ctx::Ctx;
use sake::win::handles::{Handle, Object};
use sake::win::handles::key::{KeyId, KeyRights};
use sake::win::portable::HandleOut;
use sake_kernel32::folders::Chars;

use crate::Advapi32;
use crate::cases::Advapi32Case;

use self::create::{create_path, now, reg_create_key_a, reg_create_key_ex_a, reg_create_key_ex_w, reg_create_key_w};
use self::delete::{ansi_name, reg_delete_key_a, reg_delete_key_ex_a, reg_delete_key_ex_w, reg_delete_key_w, reg_delete_tree_a, reg_delete_tree_w};
use self::open::{reg_open_key_a, reg_open_key_ex_a, reg_open_key_ex_w, reg_open_key_w};
use self::tree::{Known, Root};
pub(crate) use self::tree::Registry;

/// レジストリのキーの関数。
pub static APIS: [Api; 16] = [
    api!(Advapi32, "RegOpenKeyA", portable reg_open_key_a),
    api!(Advapi32, "RegOpenKeyW", portable reg_open_key_w),
    api!(Advapi32, "RegOpenKeyExA", portable reg_open_key_ex_a),
    api!(Advapi32, "RegOpenKeyExW", portable reg_open_key_ex_w),
    api!(Advapi32, "RegCreateKeyExA", portable reg_create_key_ex_a),
    api!(Advapi32, "RegCreateKeyExW", portable reg_create_key_ex_w),
    api!(Advapi32, "RegCreateKeyA", portable reg_create_key_a),
    api!(Advapi32, "RegCreateKeyW", portable reg_create_key_w),
    api!(Advapi32, "RegCloseKey", portable reg_close_key),
    api!(Advapi32, "RegFlushKey", portable reg_flush_key),
    api!(Advapi32, "RegDeleteKeyA", portable reg_delete_key_a),
    api!(Advapi32, "RegDeleteKeyW", portable reg_delete_key_w),
    api!(Advapi32, "RegDeleteKeyExA", portable reg_delete_key_ex_a),
    api!(Advapi32, "RegDeleteKeyExW", portable reg_delete_key_ex_w),
    api!(Advapi32, "RegDeleteTreeA", portable reg_delete_tree_a),
    api!(Advapi32, "RegDeleteTreeW", portable reg_delete_tree_w),
];

/// HKEY_CURRENT_USER
const HKEY_CURRENT_USER: u32 = 0x8000_0001;
/// HKEY_LOCAL_MACHINE
const HKEY_LOCAL_MACHINE: u32 = 0x8000_0002;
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
const INVALID_PARAMETER: u32 = 87;
const MORE_DATA: u32 = 234;
const NO_MORE_ITEMS: u32 = 259;
/// ERROR_BADKEY
const BAD_KEY: u32 = 1010;
/// ERROR_BAD_PATHNAME: 先頭が `\` の名前を RegOpenKeyExA で開く (guest/regslash.golden)。
const BAD_PATHNAME: u32 = 161;

/// ゲストの 0 で終わる A 版か W 版の名前 (NULL は空)。
///
/// # 契約
/// - 拒む: 読めない、255 文字 (A 版はバイト) を超える名前、A 版の ASCII でない名前なら `End`
/// - 後: 名前の UTF-16 の単位 (NULL なら空) @test(sake::guests regw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, Va) -> Result<Vec<u16>, End>)]
fn read_name(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, addr: Va) -> Result<Vec<u16>, End> {
    if addr.get() == 0 {
        return Ok(Vec::new());
    }
    let too_long = unsupported(api, Advapi32Case::NameOver255);
    match chars {
        Chars::Ansi => {
            let bytes = abi::read_name(ctx.process(), ctx.env(), addr, MAX_NAME, too_long).or_unsupported(api, Advapi32Case::UnreadableName)?;
            if bytes.is_ascii() { Ok(bytes.into_iter().map(u16::from).collect()) } else { Err(unsupported(api, Advapi32Case::NonAsciiName)) }
        }
        Chars::Wide => {
            let name = abi::read_wide(ctx.process(), ctx.env(), addr, MAX_NAME.saturating_add(1)).or_unsupported(api, Advapi32Case::UnreadableName)?;
            Ok(name.ok_or(too_long)?.into_units())
        }
    }
}

/// ゲストへ 32 ビットの値を書く (NULL なら書かない)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Va, u32) -> Result<(), End>)]
fn put(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, addr: Va, value: u32) -> Result<(), End> {
    if addr.get() == 0 {
        return Ok(());
    }
    abi::write_u32(ctx.process(), ctx.env(), addr, value).or_fault()?.map_err(|_| unsupported(api, Advapi32Case::UnwritableReceiver))
}

/// 開いたキーの受け取り先 `out` にハンドル `value` を書く (NULL なら書かない)。
///
/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: プログラムの番地の幅のハンドル @test(sake::guests x64outs::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 理由を覚える
fn put_handle(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, out: HandleOut, value: u32) -> Result<(), End> {
    if out.at().get() == 0 {
        return Ok(());
    }
    put_bytes(ctx, api, out.at(), &out.encoded(value))
}

/// ゲストへバイトを書く。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Va, &[u8]) -> Result<(), End>)]
fn put_bytes(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, addr: Va, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), addr, bytes).or_fault()?.map_err(|_| unsupported(api, Advapi32Case::UnwritableReceiver))
}

/// ゲストから 32 ビットの値を読む。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Va) -> Result<u32, End>)]
fn read_arg(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, addr: Va) -> Result<u32, End> {
    abi::read_value::<u32>(ctx.process(), ctx.env(), addr).or_fault()?.map_err(|_| unsupported(api, Advapi32Case::UnreadableArgs))
}

/// ハンドルの指すキーと、ハンドルを開いたときの権利。
#[derive(Clone, Copy, Debug)]
struct Opened {
    id: KeyId,
    rights: KeyRights,
}

/// ハンドルのキー。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Hkey) -> Result<Option<Opened>, End>)]
fn resolve(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, key: Hkey) -> Result<Option<Opened>, End> {
    let handle = key.0;
    match handle {
        HKEY_CURRENT_USER => return Ok(Some(Opened { id: ctx.dll_mut().registry.root(Root::User), rights: KeyRights::ALL })),
        HKEY_LOCAL_MACHINE => {
            // 64 ビットのプロセスの既定の見え方は 64 ビットの方 (guest/x64guid.golden)。
            let own = if ctx.view().is_wide() { Root::Machine64 } else { Root::Machine };
            return Ok(Some(Opened { id: ctx.dll_mut().registry.root(own), rights: KeyRights::ALL }));
        }
        _ if handle >= PREDEFINED_FIRST => return Err(unsupported(api, Advapi32Case::OtherPredefinedKey)),
        _ => {}
    }
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Key(id, rights)) if ctx.dll().registry.node(id).is_some() => Ok(Some(Opened { id, rights })),
        Some(Object::Key(..)) => Err(unsupported(api, Advapi32Case::DeletedKeyHandle)),
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_) | Object::Desktop | Object::Station | Object::Shared(_)) | None => Ok(None),
    }
}

/// 値を扱えるキー (中身を全て知っているキー)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Hkey) -> Result<Option<Opened>, End>)]
fn known_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, key: Hkey) -> Result<Option<Opened>, End> {
    let Some(opened) = resolve(ctx, api, key)? else { return Ok(None) };
    match ctx.dll().registry.node(opened.id).ok_or(state("レジストリのキー"))?.known {
        Known::All => Ok(Some(opened)),
        Known::Values | Known::Names | Known::Partial | Known::Installed => Err(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder)),
    }
}

/// 値を読めるキー (値の全てを知っているキー)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Hkey) -> Result<Option<Opened>, End>)]
fn readable_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, key: Hkey) -> Result<Option<Opened>, End> {
    let Some(opened) = resolve(ctx, api, key)? else { return Ok(None) };
    match ctx.dll().registry.node(opened.id).ok_or(state("レジストリのキー"))?.known {
        Known::All | Known::Values => Ok(Some(opened)),
        Known::Names | Known::Partial | Known::Installed => Err(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder)),
    }
}

/// キーを開いたハンドルを作り、`*result` に書く。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, KeyId, AccessMask, HandleOut) -> Result<(), End>)]
fn hand_out(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, id: KeyId, access: AccessMask, result: HandleOut) -> Result<(), End> {
    let handle = ctx.parts().1.handles.insert(Object::Key(id, KeyRights::of(access.0))).ok_or(End::Limit(kome::Resource::Objects))?;
    put_handle(ctx, api, result, handle.0)
}

/// # 契約
/// - 拒む: HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキーなら `End`
/// - 後: 予め決まったキーは何もせず 0。開いたキーのハンドルは閉じて 0。他は ERROR_INVALID_HANDLE (最後のエラーは変えない) @test(sake::guests registry::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey,)) -> Result<Reply, End>)]
fn reg_close_key(ctx: &mut Ctx<'_, '_, Advapi32>, (key,): (Hkey,)) -> Result<Reply, End> {
    const API: &str = "RegCloseKey";
    let key = key.0;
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
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_) | Object::Desktop | Object::Station | Object::Shared(_)) | None => Ok(Reply::Return(INVALID_HANDLE)),
    }
}

/// 長さをゲストの 32 ビットにする。
fn len32(len: usize) -> Result<u32, End> {
    u32::try_from(len).map_err(|_| state("値の長さ"))
}

/// # 契約
/// - 拒む: [`resolve`] の拒むハンドルなら `End`
/// - 後: キーなら 0 (sake のレジストリはプロセスの中だけにある)、キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 初めて引いた予め決まったキーの木を作った後で止まる (ゲストから見える状態は変えない)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey,)) -> Result<Reply, End>)]
fn reg_flush_key(ctx: &mut Ctx<'_, '_, Advapi32>, (key,): (Hkey,)) -> Result<Reply, End> {
    match resolve(ctx, "RegFlushKey", key)? {
        Some(_) => Ok(Reply::Return(SUCCESS)),
        None => Ok(Reply::Return(INVALID_HANDLE)),
    }
}
