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
mod names;
mod processor;
#[cfg(kani)]
mod proofs;
mod tree;
pub(super) mod values;
mod windows;

use self::answers::{KEY_WOW64_32KEY, KEY_WOW64_64KEY, View, empty_name_handle, view_of};
use self::names::{BACKSLASH, Spelling, child, parts, walk};
pub(crate) use self::tree::Registry;
use self::tree::{Known, Node, Root};
use crate::cases::Advapi32Case;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::handles::{Handle, Object};
use sake::win::handles::key::{KeyId, KeyRights, MAXIMUM_ALLOWED};
use sake::win::{Reply, state};
use sake::win::args::{Hkey, AccessMask, Index, Options, Reserved};
use sake::win::ctx::Ctx;
use sake::win::kernel32::folders::Chars;
use crate::Advapi32;
use sake::end::End;
use sake::guest::Va;

/// レジストリのキーの関数。
pub static APIS: [Api; 17] = [
    api!(Advapi32, "RegOpenKeyA", reg_open_key_a),
    api!(Advapi32, "RegOpenKeyW", reg_open_key_w),
    api!(Advapi32, "RegOpenKeyExA", reg_open_key_ex_a),
    api!(Advapi32, "RegOpenKeyExW", reg_open_key_ex_w),
    api!(Advapi32, "RegCreateKeyExA", reg_create_key_ex_a),
    api!(Advapi32, "RegCreateKeyExW", reg_create_key_ex_w),
    api!(Advapi32, "RegCreateKeyA", reg_create_key_a),
    api!(Advapi32, "RegCreateKeyW", reg_create_key_w),
    api!(Advapi32, "RegCloseKey", reg_close_key),
    api!(Advapi32, "RegFlushKey", reg_flush_key),
    api!(Advapi32, "RegEnumKeyExA", reg_enum_key_ex_a),
    api!(Advapi32, "RegDeleteKeyA", reg_delete_key_a),
    api!(Advapi32, "RegDeleteKeyW", reg_delete_key_w),
    api!(Advapi32, "RegDeleteKeyExA", reg_delete_key_ex_a),
    api!(Advapi32, "RegDeleteKeyExW", reg_delete_key_ex_w),
    api!(Advapi32, "RegDeleteTreeA", reg_delete_tree_a),
    api!(Advapi32, "RegDeleteTreeW", reg_delete_tree_w),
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
        HKEY_LOCAL_MACHINE => return Ok(Some(Opened { id: ctx.dll_mut().registry.root(Root::Machine), rights: KeyRights::ALL })),
        _ if handle >= PREDEFINED_FIRST => return Err(unsupported(api, Advapi32Case::OtherPredefinedKey)),
        _ => {}
    }
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Key(id, rights)) if ctx.dll().registry.node(id).is_some() => Ok(Some(Opened { id, rights })),
        Some(Object::Key(..)) => Err(unsupported(api, Advapi32Case::DeletedKeyHandle)),
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Desktop | Object::Station) | None => Ok(None),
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, KeyId, AccessMask, Va) -> Result<(), End>)]
fn hand_out(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, id: KeyId, access: AccessMask, result: Va) -> Result<(), End> {
    let handle = ctx.parts().1.handles.insert(Object::Key(id, KeyRights::of(access.0))).ok_or(End::Limit(kome::Resource::Objects))?;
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, KeyId, &[u16], AccessMask, Va) -> Result<Reply, End>)]
fn open_named(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, from: KeyId, name: &[u16], access: AccessMask, result: Va) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Hkey, &[u16], Va) -> Result<Option<Reply>, End>)]
fn same_root(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, key: Hkey, name: &[u16], result: Va) -> Result<Option<Reply>, End> {
    let Some(same) = empty_name_handle(key.0).filter(|_| name.is_empty()) else { return Ok(None) };
    put(ctx, api, result, same)?;
    Ok(Some(Reply::Return(SUCCESS)))
}

/// RegOpenKeyExA と RegOpenKeyExW。
///
/// # 契約
/// - 拒む: 0 でない options、[`view_of`] の拒む WOW64 の見え方、A 版で空の名前で予め決まったキーを開く、W 版の先頭が `\` の名前 (どちらも Windows で測っていない)、[`resolve`]・[`walk`] の拒む名前なら `End`
/// - 後: 名前の先のキーを `access` の権利で開いて `*result` にハンドルを書き 0 (終わりの `\` と続いた `\\` は飛ばす。空か NULL の名前は、予め決まったキーならそのハンドルをそのまま、開いたキーなら同じキーの新しいハンドル)。無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND、キーでないハンドルは `*result` を NULL にして ERROR_INVALID_HANDLE、先頭が `\` の名前は `*result` を NULL にして ERROR_BAD_PATHNAME、KEY_WOW64_64KEY と KEY_WOW64_32KEY の両方は `*result` を NULL にして ERROR_INVALID_PARAMETER @test(sake::guests wincurver::the_default_host_matches_windows) @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regslash::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, Options, AccessMask, Va)) -> Result<Reply, End>)]
fn open_key_ex(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, options, access, result): (Hkey, Va, Options, AccessMask, Va)) -> Result<Reply, End> {
    if options.0 != 0 {
        return Err(unsupported(api, Advapi32Case::NonzeroOptions));
    }
    let Some(view) = view_of(key.0, access.0) else { return Err(unsupported(api, Advapi32Case::Wow64KeyView)) };
    let name = read_name(ctx, api, chars, name)?;
    if chars == Chars::Ansi && name.is_empty() && key.0 >= PREDEFINED_FIRST {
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
    let from = match view {
        View::Own => from,
        View::Machine64 => ctx.dll_mut().registry.root(Root::Machine64),
        // 両方の印は受け取り先を NULL にして ERROR_INVALID_PARAMETER (最後のエラーは変えない。guest/wincurver.golden)。
        View::Both => {
            put(ctx, api, result, 0)?;
            return Ok(Reply::Return(INVALID_PARAMETER));
        }
    };
    open_named(ctx, api, from, &name, access, result)
}

/// # 契約
/// - 拒む: [`open_key_ex`] の拒むもの
/// - 後: [`open_key_ex`] の A 版の答え @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regslash::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Options, AccessMask, Va)) -> Result<Reply, End>)]
fn reg_open_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Options, AccessMask, Va)) -> Result<Reply, End> {
    open_key_ex(ctx, "RegOpenKeyExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`open_key_ex`] の拒むもの
/// - 後: [`open_key_ex`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Options, AccessMask, Va)) -> Result<Reply, End>)]
fn reg_open_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Options, AccessMask, Va)) -> Result<Reply, End> {
    open_key_ex(ctx, "RegOpenKeyExW", Chars::Wide, args)
}

/// RegOpenKeyA・RegCreateKeyA とその W 版の引数のキーと名前。キーでないハンドルは `*result` を NULL にして `None`。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, Va)) -> Result<Option<(Opened, Vec<u16>)>, End>)]
fn named_under(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, result): (Hkey, Va, Va)) -> Result<Option<(Opened, Vec<u16>)>, End> {
    let name = read_name(ctx, api, chars, name)?;
    let Some(opened) = resolve(ctx, api, key)? else {
        put(ctx, api, result, 0)?;
        return Ok(None);
    };
    Ok(Some((opened, name)))
}

/// RegOpenKeyA と RegOpenKeyW。空か NULL の名前は、渡されたハンドルをそのまま `*result` に書く。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, Va)) -> Result<Reply, End>)]
fn open_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, result): (Hkey, Va, Va)) -> Result<Reply, End> {
    let Some((opened, name)) = named_under(ctx, api, chars, (key, name, result))? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if name.is_empty() {
        put(ctx, api, result, key.0)?;
        return Ok(Reply::Return(SUCCESS));
    }
    open_named(ctx, api, opened.id, &name, AccessMask(MAXIMUM_ALLOWED), result)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Va)) -> Result<Reply, End>)]
fn reg_open_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Va)) -> Result<Reply, End> {
    open_key(ctx, "RegOpenKeyA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Va)) -> Result<Reply, End>)]
fn reg_open_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Va)) -> Result<Reply, End> {
    open_key(ctx, "RegOpenKeyW", Chars::Wide, args)
}

/// 名前の並びの先のキーを、無ければ途中も作ってたどる。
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, Reserved, Va, Options, AccessMask, Va, Va, Va)) -> Result<Reply, End>)]
fn create_key_ex(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, reserved, class, options, access, security, result, disposition): (Hkey, Va, Reserved, Va, Options, AccessMask, Va, Va, Va)) -> Result<Reply, End> {
    if reserved.0 != 0 || options.0 != 0 {
        return Err(unsupported(api, Advapi32Case::NonzeroReservedOrOptions));
    }
    if !read_name(ctx, api, chars, class)?.is_empty() {
        return Err(unsupported(api, Advapi32Case::ClassName));
    }
    if security.get() != 0 {
        return Err(unsupported(api, Advapi32Case::SecurityAttributes));
    }
    if access.0 & (KEY_WOW64_64KEY | KEY_WOW64_32KEY) != 0 {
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Reserved, Va, Options, AccessMask, Va, Va, Va)) -> Result<Reply, End>)]
fn reg_create_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Reserved, Va, Options, AccessMask, Va, Va, Va)) -> Result<Reply, End> {
    create_key_ex(ctx, "RegCreateKeyExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`create_key_ex`] の拒むもの
/// - 後: [`create_key_ex`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Reserved, Va, Options, AccessMask, Va, Va, Va)) -> Result<Reply, End>)]
fn reg_create_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Reserved, Va, Options, AccessMask, Va, Va, Va)) -> Result<Reply, End> {
    create_key_ex(ctx, "RegCreateKeyExW", Chars::Wide, args)
}

/// RegCreateKeyA と RegCreateKeyW: 全ての権利で作る。空か NULL の名前は、予め決まったキーならそのハンドルをそのまま書き、
/// 開いたキーなら何も書かずに ERROR_BADKEY (guest/regops.golden)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, Va)) -> Result<Reply, End>)]
fn create_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, result): (Hkey, Va, Va)) -> Result<Reply, End> {
    let Some((opened, name)) = named_under(ctx, api, chars, (key, name, result))? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if name.is_empty() {
        if key.0 < PREDEFINED_FIRST {
            return Ok(Reply::Return(BAD_KEY));
        }
        put(ctx, api, result, key.0)?;
        return Ok(Reply::Return(SUCCESS));
    }
    let (at, _) = create_path(&mut ctx.dll_mut().registry, api, opened.id, &name)?;
    hand_out(ctx, api, at, AccessMask(MAXIMUM_ALLOWED), result)?;
    Ok(Reply::Return(SUCCESS))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Va)) -> Result<Reply, End>)]
fn reg_create_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Va)) -> Result<Reply, End> {
    create_key(ctx, "RegCreateKeyA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Va)) -> Result<Reply, End>)]
fn reg_create_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Va)) -> Result<Reply, End> {
    create_key(ctx, "RegCreateKeyW", Chars::Wide, args)
}

/// # 契約
/// - 拒む: HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキーなら `End`
/// - 後: 予め決まったキーは何もせず 0。開いたキーのハンドルは閉じて 0。他は ERROR_INVALID_HANDLE (最後のエラーは変えない) @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Desktop | Object::Station) | None => Ok(Reply::Return(INVALID_HANDLE)),
    }
}

/// 長さをゲストの 32 ビットにする。
fn len32(len: usize) -> Result<u32, End> {
    u32::try_from(len).map_err(|_| state("値の長さ"))
}

/// # 契約
/// - 拒む: [`resolve`] の拒むハンドルなら `End`
/// - 後: キーなら 0 (sake のレジストリはプロセスの中だけにある)、キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 初めて引いた予め決まったキーの木を作った後で止まる (ゲストから見える状態は変えない)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey,)) -> Result<Reply, End>)]
fn reg_flush_key(ctx: &mut Ctx<'_, '_, Advapi32>, (key,): (Hkey,)) -> Result<Reply, End> {
    match resolve(ctx, "RegFlushKey", key)? {
        Some(_) => Ok(Reply::Return(SUCCESS)),
        None => Ok(Reply::Return(INVALID_HANDLE)),
    }
}

/// A 版で答えるキーの名前のバイト (終わりの 0 を含めない)。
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Index, Va, Va, Reserved, Va, Va, Va)) -> Result<Reply, End>)]
fn reg_enum_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, index, name, len, reserved, class, class_len, time): (Hkey, Index, Va, Va, Reserved, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "RegEnumKeyExA";
    if reserved.0 != 0 || class.get() != 0 || class_len.get() != 0 || time.get() != 0 {
        return Err(unsupported(API, Advapi32Case::ReservedClassOrTimeOut));
    }
    let Some(Opened { id, rights }) = known_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.enumerate() {
        return Err(unsupported(API, Advapi32Case::UnmeasuredKeyRights));
    }
    let children = &ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?.children;
    let Some(child) = usize::try_from(index.0).ok().and_then(|index| children.values().nth(index)) else {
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

/// `from` の下の名前のキー (空の名前は `from` 自身) を消す。子のあるキーは消さない。ハンドルの権利は問わない。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, KeyId, &[u16]) -> Result<Reply, End>)]
fn delete_named(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, from: KeyId, name: &[u16]) -> Result<Reply, End> {
    let Some(id) = walk(&ctx.dll().registry, api, from, name, Spelling::Strict)? else { return Ok(Reply::Return(FILE_NOT_FOUND)) };
    if !removable(&ctx.dll().registry, api, id)?.children.is_empty() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    ctx.dll_mut().registry.remove(id);
    Ok(Reply::Return(SUCCESS))
}

/// 消せるキー (中身を全て知っているキー)。
fn removable<'a>(registry: &'a Registry, api: &'static str, id: KeyId) -> Result<&'a Node, End> {
    let node = registry.node(id).ok_or(state("レジストリのキー"))?;
    match node.known {
        Known::All => Ok(node),
        Known::Values | Known::Names | Known::Partial | Known::Installed => Err(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder)),
    }
}

/// RegDeleteKeyExA と RegDeleteKeyExW (印の無い RegDeleteKeyA と RegDeleteKeyW も同じ): `access` の WOW64 の印でキーの見え方を選ぶ。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End>)]
fn delete_key_ex(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, access, reserved): (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End> {
    let Some(view) = view_of(key.0, access.0) else { return Err(unsupported(api, Advapi32Case::Wow64KeyView)) };
    if name.get() == 0 || reserved.0 != 0 {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let name = read_name(ctx, api, chars, name)?;
    let Some(Opened { id: from, .. }) = resolve(ctx, api, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let from = match view {
        View::Own => from,
        View::Machine64 => ctx.dll_mut().registry.root(Root::Machine64),
        View::Both => return Ok(Reply::Return(INVALID_PARAMETER)),
    };
    delete_named(ctx, api, from, &name)
}

/// RegDeleteTreeA と RegDeleteTreeW: 名前があればそのキーを下ごと消し、空か NULL なら `key` の下のキーと値を消す。
/// ハンドルに値を読む権利が無いか、値があるのに書く権利が無ければ、下のキーだけを消して ERROR_ACCESS_DENIED
/// (guest/regops.golden)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va)) -> Result<Reply, End>)]
fn delete_tree(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name): (Hkey, Va)) -> Result<Reply, End> {
    let name = read_name(ctx, api, chars, name)?;
    let Some(Opened { id: from, rights }) = resolve(ctx, api, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let Some(top) = walk(&ctx.dll().registry, api, from, &name, Spelling::Strict)? else { return Ok(Reply::Return(FILE_NOT_FOUND)) };
    let registry = &ctx.dll().registry;
    let mut below = Vec::new();
    let mut pending = vec![top];
    while let Some(id) = pending.pop() {
        pending.extend(removable(registry, api, id)?.children.values().copied());
        below.push(id);
    }
    let registry = &mut ctx.dll_mut().registry;
    // 親を子より先に積んだので、後ろから消すと子のないキーになっている。`top` は `below` の先頭。
    for id in below.into_iter().skip(usize::from(name.is_empty())).rev() {
        registry.remove(id);
    }
    if name.is_empty() {
        let values = &mut registry.node_mut(top).ok_or(state("レジストリのキー"))?.values;
        let allowed = rights.query() && (values.is_empty() || rights.set());
        if !allowed {
            return Ok(Reply::Return(ACCESS_DENIED));
        }
        values.clear();
    }
    Ok(Reply::Return(SUCCESS))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va)) -> Result<Reply, End>)]
fn reg_delete_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va)) -> Result<Reply, End> {
    delete_key_ex(ctx, "RegDeleteKeyA", Chars::Ansi, (args.0, args.1, AccessMask(0), Reserved(0)))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va)) -> Result<Reply, End>)]
fn reg_delete_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va)) -> Result<Reply, End> {
    delete_key_ex(ctx, "RegDeleteKeyW", Chars::Wide, (args.0, args.1, AccessMask(0), Reserved(0)))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End>)]
fn reg_delete_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End> {
    delete_key_ex(ctx, "RegDeleteKeyExA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End>)]
fn reg_delete_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End> {
    delete_key_ex(ctx, "RegDeleteKeyExW", Chars::Wide, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va)) -> Result<Reply, End>)]
fn reg_delete_tree_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va)) -> Result<Reply, End> {
    delete_tree(ctx, "RegDeleteTreeA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va)) -> Result<Reply, End>)]
fn reg_delete_tree_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va)) -> Result<Reply, End> {
    delete_tree(ctx, "RegDeleteTreeW", Chars::Wide, args)
}
