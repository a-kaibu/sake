//! 端末のサーバーとセッションの問い合わせ (`WTSOpenServer`・`WTSCloseServer`・`WTSEnumerateSessions`・
//! `WTSQuerySessionInformation`・`WTSFreeMemory`)。
//!
//! 答えは Windows 実機 (guest/wtsquery.golden) で測った。中身は [`sake_kernel32_core::sessions`] が作る。サーバーのハンドルは
//! ヒープのブロックの番地で、`.` と届かない名前も開けて、問い合わせで失敗する。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::account::{MACHINE_NAME, USER_NAME};
use sake_kernel32_core::sessions::{Asked, Clock, Form, Listing, Names, Refusal, Server, Told, query};

use crate::wtsapi32::Wtsapi32;
use crate::wtsapi32::cases::Wtsapi32Case;

/// サーバーとセッションの関数。
pub static APIS: [Api; 8] = [
    api!(Wtsapi32, "WTSOpenServerA", wts_open_server_a),
    api!(Wtsapi32, "WTSOpenServerW", wts_open_server_w),
    api!(Wtsapi32, "WTSCloseServer", wts_close_server),
    api!(Wtsapi32, "WTSEnumerateSessionsA", wts_enumerate_sessions_a),
    api!(Wtsapi32, "WTSEnumerateSessionsW", wts_enumerate_sessions_w),
    api!(Wtsapi32, "WTSQuerySessionInformationA", wts_query_session_information_a),
    api!(Wtsapi32, "WTSQuerySessionInformationW", wts_query_session_information_w),
    api!(Wtsapi32, "WTSFreeMemory", wts_free_memory),
];

/// サーバーのハンドルにするブロックのバイト数。
const HANDLE_SIZE: u32 = 4;
/// 読むサーバーの名前の最も長い文字数。
const NAME_LIMIT: usize = 260;

/// 名前 `name` の相手を開いて、ハンドルを返す。
///
/// # 契約
/// - 拒む: 読めない名前と取れないヒープは `End`
/// - 後: ハンドルを返して最後のエラーを 0 にする @test(sake::guests wtsquery::the_default_host_matches_windows)
/// - 変える: ctx
fn open(ctx: &mut Ctx<'_, '_, Wtsapi32>, api: &'static str, name: Va, form: Form) -> Result<Reply, End> {
    let units: Vec<u16> = if name.get() == 0 {
        Vec::new()
    } else {
        match form {
            Form::Ansi => abi::read_c_string(ctx.process(), ctx.env(), name, NAME_LIMIT).or_unsupported(api, Wtsapi32Case::UnreadableServerName)?.ok_or(unsupported(api, Wtsapi32Case::UnreadableServerName))?.into_iter().map(u16::from).collect(),
            Form::Wide => abi::read_wide(ctx.process(), ctx.env(), name, NAME_LIMIT).or_unsupported(api, Wtsapi32Case::UnreadableServerName)?.ok_or(unsupported(api, Wtsapi32Case::UnreadableServerName))?.units().to_vec(),
        }
    };
    let handle = ctx.heap_alloc(HANDLE_SIZE)?.ok_or(unsupported(api, Wtsapi32Case::HeapExhausted))?;
    ctx.dll_mut().servers.insert(handle, Server::named(&units, MACHINE_NAME));
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(handle))
}

#[flux_rs::spec(fn(&mut Ctx<Wtsapi32>, (Va,)) -> Result<Reply, End>)]
fn wts_open_server_a(ctx: &mut Ctx<'_, '_, Wtsapi32>, (name,): (Va,)) -> Result<Reply, End> {
    open(ctx, "WTSOpenServerA", name, Form::Ansi)
}

#[flux_rs::spec(fn(&mut Ctx<Wtsapi32>, (Va,)) -> Result<Reply, End>)]
fn wts_open_server_w(ctx: &mut Ctx<'_, '_, Wtsapi32>, (name,): (Va,)) -> Result<Reply, End> {
    open(ctx, "WTSOpenServerW", name, Form::Wide)
}

/// `WTSCloseServer(ハンドル)`。
///
/// # 契約
/// - 拒む: 開いていないハンドルは `End`
/// - 後: NULL は何もしない。他はハンドルを閉じる。最後のエラーは変えない @test(sake::guests wtsquery::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<Wtsapi32>, (Va,)) -> Result<Reply, End>)]
fn wts_close_server(ctx: &mut Ctx<'_, '_, Wtsapi32>, (server,): (Va,)) -> Result<Reply, End> {
    const API: &str = "WTSCloseServer";
    if server.get() != 0 {
        ctx.dll_mut().servers.remove(&server.get()).ok_or(unsupported(API, Wtsapi32Case::UnknownServer))?;
        if !ctx.heap_free(server.get()) {
            return Err(unsupported(API, Wtsapi32Case::UnknownServer));
        }
    }
    Ok(Reply::Return(0))
}

/// ハンドル `server` の相手。NULL (WTS_CURRENT_SERVER_HANDLE) はこの機械。
fn server_of(ctx: &Ctx<'_, '_, Wtsapi32>, api: &'static str, server: Va) -> Result<Server, End> {
    if server.get() == 0 {
        return Ok(Server::Local);
    }
    ctx.dll().servers.get(&server.get()).copied().ok_or(unsupported(api, Wtsapi32Case::UnknownServer))
}

/// 番地 `out` に語 `value` を書く。
fn put(ctx: &mut Ctx<'_, '_, Wtsapi32>, api: &'static str, out: Va, value: u32) -> Result<(), End> {
    abi::write_u32(ctx.process(), ctx.env(), out, value).or_unsupported(api, Wtsapi32Case::UnwritableOut)
}

/// `len` バイトのヒープのブロックを取り、番地から作った中身を書く。
fn block(ctx: &mut Ctx<'_, '_, Wtsapi32>, api: &'static str, len: u32, bytes: impl FnOnce(u32) -> Vec<u8>) -> Result<u32, End> {
    let base = ctx.heap_alloc(len)?.ok_or(unsupported(api, Wtsapi32Case::HeapExhausted))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(base), &bytes(base)).or_unsupported(api, Wtsapi32Case::UnwritableOut)?;
    Ok(base)
}

/// `WTSEnumerateSessions(サーバー, 予約, 版, 一覧の出力先, 数の出力先)`。
///
/// # 契約
/// - 拒む: 開いていないハンドル、取れないヒープ、書けない出力先は `End`
/// - 後: NULL の出力先は FALSE と 1784。予約が 0 でないか版が 1 でなければ出力先に 0 を書いて ERROR_INVALID_PARAMETER、`.` は
///   ERROR_ACCESS_DENIED、届かない相手は 1722。他は一覧と数を書いて TRUE と最後のエラー 0 @test(sake::guests wtsquery::the_default_host_matches_windows)
/// - 変える: ctx
fn enumerate(ctx: &mut Ctx<'_, '_, Wtsapi32>, api: &'static str, (server, reserved, version, out, count): EnumerateArgs, form: Form) -> Result<Reply, End> {
    if out.get() == 0 || count.get() == 0 {
        return ctx.fail(WinError::WTS_NULL_OUT, FALSE);
    }
    let refused = if reserved.0 != 0 || version.0 != 1 {
        Some(WinError::INVALID_PARAMETER)
    } else {
        match server_of(ctx, api, server)? {
            Server::Local => None,
            Server::Dot => Some(WinError::ACCESS_DENIED),
            Server::Remote => Some(WinError::code::<1722>()),
        }
    };
    if let Some(error) = refused {
        put(ctx, api, out, 0)?;
        put(ctx, api, count, 0)?;
        return ctx.fail(error, FALSE);
    }
    let len = sake_num::len32(Listing { base: 0, form }.bytes().len()).ok_or(unsupported(api, Wtsapi32Case::HeapExhausted))?;
    let base = block(ctx, api, len, |base| Listing { base, form }.bytes())?;
    put(ctx, api, out, base)?;
    put(ctx, api, count, Listing::COUNT)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// `WTSEnumerateSessions` の引数。
type EnumerateArgs = (Va, Number, Number, Va, Va);

#[flux_rs::spec(fn(&mut Ctx<Wtsapi32>, (Va, Number, Number, Va, Va)) -> Result<Reply, End>)]
fn wts_enumerate_sessions_a(ctx: &mut Ctx<'_, '_, Wtsapi32>, args: EnumerateArgs) -> Result<Reply, End> {
    enumerate(ctx, "WTSEnumerateSessionsA", args, Form::Ansi)
}

#[flux_rs::spec(fn(&mut Ctx<Wtsapi32>, (Va, Number, Number, Va, Va)) -> Result<Reply, End>)]
fn wts_enumerate_sessions_w(ctx: &mut Ctx<'_, '_, Wtsapi32>, args: EnumerateArgs) -> Result<Reply, End> {
    enumerate(ctx, "WTSEnumerateSessionsW", args, Form::Wide)
}

/// `WTSQuerySessionInformation(サーバー, セッション, 種類, 入れ物の出力先, 長さの出力先)`。
///
/// # 契約
/// - 拒む: 開いていないハンドル、取れないヒープ、書けない出力先は `End`
/// - 後: NULL の出力先は FALSE と 1784。この機械でない相手は ERROR_INVALID_PARAMETER。他は [`query`] の答え。失敗は出力先に触れない @test(sake::guests wtsquery::the_default_host_matches_windows)
/// - 変える: ctx
fn information(ctx: &mut Ctx<'_, '_, Wtsapi32>, api: &'static str, (server, session, kind, out, size): QueryArgs, form: Form) -> Result<Reply, End> {
    if out.get() == 0 || size.get() == 0 {
        return ctx.fail(WinError::WTS_NULL_OUT, FALSE);
    }
    if server_of(ctx, api, server)? != Server::Local {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let clock = Clock { started: ctx.core().process_created(), now: ctx.env().host.wall().utc };
    let names = Names { user: USER_NAME, computer: MACHINE_NAME };
    let answer = match query(Asked { session: session.0, kind: kind.0, form }, &names, &clock) {
        Ok(answer) => answer,
        Err(refusal) => return ctx.fail(refused(refusal), FALSE),
    };
    let len = sake_num::len32(answer.bytes.len()).ok_or(unsupported(api, Wtsapi32Case::HeapExhausted))?;
    let base = block(ctx, api, len, |_| answer.bytes)?;
    put(ctx, api, out, base)?;
    put(ctx, api, size, len)?;
    match answer.told {
        Told::Unchanged => {}
        Told::Success => ctx.set_last_error(WinError::SUCCESS)?,
        Told::NoToken => ctx.set_last_error(WinError::NO_TOKEN)?,
    }
    Ok(Reply::Return(TRUE))
}

/// 問い合わせの失敗の Win32 のエラー。
#[flux_rs::spec(fn(Refusal) -> WinError)]
const fn refused(refusal: Refusal) -> WinError {
    match refusal {
        Refusal::NotFound => WinError::FILE_NOT_FOUND,
        Refusal::InvalidParameter => WinError::INVALID_PARAMETER,
        Refusal::NotSupported => WinError::NOT_SUPPORTED,
        Refusal::Unavailable => WinError::code::<1722>(),
        Refusal::OutOfRange => WinError::code::<1733>(),
        Refusal::Silent => WinError::SUCCESS,
    }
}

/// `WTSQuerySessionInformation` の引数。
type QueryArgs = (Va, Number, Number, Va, Va);

#[flux_rs::spec(fn(&mut Ctx<Wtsapi32>, (Va, Number, Number, Va, Va)) -> Result<Reply, End>)]
fn wts_query_session_information_a(ctx: &mut Ctx<'_, '_, Wtsapi32>, args: QueryArgs) -> Result<Reply, End> {
    information(ctx, "WTSQuerySessionInformationA", args, Form::Ansi)
}

#[flux_rs::spec(fn(&mut Ctx<Wtsapi32>, (Va, Number, Number, Va, Va)) -> Result<Reply, End>)]
fn wts_query_session_information_w(ctx: &mut Ctx<'_, '_, Wtsapi32>, args: QueryArgs) -> Result<Reply, End> {
    information(ctx, "WTSQuerySessionInformationW", args, Form::Wide)
}

/// `WTSFreeMemory(番地)`。
///
/// # 契約
/// - 拒む: この関数群が渡したのでない番地は `End`
/// - 後: NULL は何もしない。他はブロックを返す。最後のエラーは変えない @test(sake::guests wtsquery::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<Wtsapi32>, (Va,)) -> Result<Reply, End>)]
fn wts_free_memory(ctx: &mut Ctx<'_, '_, Wtsapi32>, (memory,): (Va,)) -> Result<Reply, End> {
    if memory.get() != 0 && !ctx.heap_free(memory.get()) {
        return Err(unsupported("WTSFreeMemory", Wtsapi32Case::ForeignMemory));
    }
    Ok(Reply::Return(0))
}
