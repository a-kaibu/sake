//! 実装している Win32 の関数。
//!
//! 一つの関数は、表 [`APIS`] の一行と、引数を固定長の配列で受け取る処理の関数からなる。
//! 引数の数は処理の関数の型から決まるので、表の数と処理が食い違うことはない。各関数の契約
//! (扱う使い方、返す値とエラー、扱わない使い方) は `docs/apis.toml` の台帳が持ち、sake-lint が
//! 表と台帳の一致を確かめる。

use std::collections::BTreeMap;

use kome::{
    Deadline, Duration, Interruptible, IoLinks, Resource, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitStart,
};

use super::error::{INFINITE, INVALID_HANDLE_VALUE, STILL_ACTIVE, WAIT_FAILED, WinError};
use super::handles::{Handle, Object};
use super::mutex::{Name, read_name};
use super::{Direction, Env, Outgoing, Pending, Reply, Windows, access_violation, state};
use crate::end::{End, Unsupported, or_limit};
use crate::guest::{Va, host_len};
use crate::host::Transfer;
use sake_cpu::exec::Access;

/// 引数の数の上限 (CreateFontA の 14)。[`api!`] は表の行ごとに、引数の数がこれを超えないことをコンパイルで確かめる。
pub const MAX_ARGS: usize = 14;

/// 一つの呼び出し。
#[derive(Debug)]
pub struct Call<'a> {
    /// 呼び出したスレッド。
    pub thread: ThreadId,
    /// 呼び出された入口のアドレス (例外の発生位置に使う)。
    pub eip: u32,
    /// スタックから読んだ引数。
    pub args: &'a [u32],
}

/// 処理の関数。生の関数の型 (`for<'a> fn(..)`) を欄に持つと、表の一行の名前を読むだけで Flux が
/// 止まるので、名前のある型に包む。
#[derive(Clone, Copy, Debug)]
pub struct Handler(pub fn(&mut Windows, &mut Env<'_>, &Call<'_>) -> Result<Reply, End>);

/// 表の一行。
#[derive(Clone, Copy, Debug)]
pub struct Api {
    /// モジュール (小文字、拡張子なし)。
    pub module: &'static str,
    /// 関数の名前。
    pub name: &'static str,
    /// 引数の数 (stdcall で呼び出し先が捨てる 4 バイトの数)。
    pub args: u8,
    /// 処理。
    pub call: Handler,
}

/// 呼び出したスレッドと位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct At {
    /// 呼び出したスレッド。
    pub(crate) thread: ThreadId,
    /// 呼び出された入口のアドレス。
    pub(crate) eip: u32,
}

/// 表の一行を作る。引数の数を処理の関数の配列の長さから決める。
macro_rules! api {
    ($module:literal, $name:literal, $handler:ident, $count:literal) => {
        Api {
            module: $module,
            name: $name,
            args: {
                const _: () = assert!($crate::win::api::MAX_ARGS.checked_sub($count).is_some(), "引数の数が MAX_ARGS を超える");
                $count
            },
            call: $crate::win::api::Handler(|win, env, call| {
                let args: [u32; $count] =
                    call.args.try_into().map_err(|_| $crate::end::End::Broken($crate::end::Broken::State("引数の数が表と違う")))?;
                $handler(win, env, $crate::win::api::At { thread: call.thread, eip: call.eip }, args)
            }),
        }
    };
}
pub(crate) use api;

/// 実装している関数。
pub static APIS: [Api; 19] = [
    api!("kernel32", "GetStdHandle", get_std_handle, 1),
    api!("kernel32", "WriteFile", write_file, 5),
    api!("kernel32", "ReadFile", read_file, 5),
    api!("kernel32", "VirtualAlloc", virtual_alloc, 4),
    api!("kernel32", "VirtualFree", virtual_free, 3),
    api!("kernel32", "VirtualQuery", virtual_query, 3),
    api!("kernel32", "VirtualProtect", virtual_protect, 4),
    api!("kernel32", "CreateEventA", create_event_a, 4),
    api!("kernel32", "SetEvent", set_event, 1),
    api!("kernel32", "WaitForSingleObject", wait_for_single_object, 2),
    api!("kernel32", "CreateThread", create_thread, 6),
    api!("kernel32", "GetExitCodeThread", get_exit_code_thread, 2),
    api!("kernel32", "GetLastError", get_last_error, 0),
    api!("kernel32", "SetLastError", set_last_error, 1),
    api!("kernel32", "SetErrorMode", set_error_mode, 1),
    api!("kernel32", "ExitProcess", exit_process, 1),
    api!("kernel32", "GetCurrentThreadId", get_current_thread_id, 0),
    api!("kernel32", "GetCurrentProcessId", get_current_process_id, 0),
    api!("kernel32", "GetCurrentProcess", get_current_process, 0),
];

/// 関数の表 (kernel32・user32・gdi32・winmm・ddraw)。境界の入口は (表の番号、表の中の位置) で関数を指す。
pub static TABLES: [&[Api]; 85] = [&APIS, &super::sync::APIS, &super::dsound::api::APIS, &super::user::api::APIS, &super::gdi::api::APIS, &super::winmm::api::APIS, &super::ddraw::api::APIS, &super::slots::APIS, &super::process::APIS, &super::environ::APIS, &super::crt::APIS, &super::seek::APIS, &super::threading::APIS, &super::codepage::APIS, &super::console::APIS, &super::library::APIS, &super::exception::APIS, &super::mutex::APIS, &super::clock::APIS, &super::dynamic::APIS, &super::winmm::timer::APIS, &super::resource::APIS, &super::user::keyboard::APIS, &super::nls::APIS, &super::version::APIS, &super::user::frame::APIS, &super::user::place::APIS, &super::gdi::device::APIS, &super::gdi::palette::APIS, &super::gdi::pen::APIS, &super::gdi::object::APIS, &super::user::display::APIS, &super::user::cursor::APIS, &super::user::icons::APIS, &super::winmm::joystick::APIS, &super::heap::APIS, &super::global::APIS, &super::registry::APIS, &super::semaphore::APIS, &super::priority::APIS, &super::user::track::APIS, &super::user::capture::APIS, &super::folders::APIS, &super::winmm::errortext::APIS, &super::seh::APIS, &super::close::APIS, &super::lstr::APIS, &super::muldiv::APIS, &super::atoms::APIS, &super::user::spi::APIS, &super::user::atoms::APIS, &super::user::monitors::APIS, &super::ctype::APIS, &super::gdi::font::APIS, &super::user::accel::APIS, &super::user::menu::APIS, &super::ole32::APIS, &super::codepage::bytemap::APIS, &super::user::menus::APIS, &super::affinity::APIS, &super::interlocked::APIS, &super::memstatus::APIS, &super::codepage::compare::APIS, &super::winmm::mixer::APIS, &super::winmm::mci::APIS, &super::fileversion::APIS, &super::special::APIS, &super::user::enumerate::APIS, &super::find::APIS, &super::open::APIS, &super::dostime::APIS, &super::user::wintext::APIS, &super::user::drawtext::APIS, &super::findres::APIS, &super::gdi::attrs::APIS, &super::user::syscolor::APIS, &super::user::menustate::APIS, &super::user::setmenu::APIS, &super::picture::APIS, &super::user::insertmenu::APIS, &super::gdi::fontlist::APIS, &super::user::rects::APIS, &super::gdi::regions::APIS, &super::gdi::text::APIS, &super::gdi::textdraw::APIS];

/// 表の中の関数を探す。
///
/// # 契約
/// - 前: なし
/// - 拒む: どの表にも無ければ `None`
/// - 後: 表の順で最初に見つかる、その名前の関数の表の番号と位置 @test(every_api_is_found_where_the_tables_put_it)
#[must_use]
pub fn find(module: &str, name: &str) -> Option<(usize, usize)> {
    TABLES.iter().enumerate().find_map(|(table, apis)| {
        apis.iter().position(|spec| spec.module == module && spec.name == name).map(|index| (table, index))
    })
}

/// 序数で import される関数 (モジュール、序数、名前)。序数は Windows の DLL の export の序数と同じ
/// (NScripter は oleaut32 を序数だけで import する)。
pub static ORDINALS: [(&str, u16, &str); 1] = [("oleaut32", 418, "OleLoadPicture")];

/// import の記号 (名前か序数) の関数。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 名前なら [`find`]、序数なら [`ORDINALS`] の名前の [`find`]。無ければ `None` @test(every_ordinal_names_an_api) @test(sake::olepicture olepicture::the_default_host_matches_windows)
#[must_use]
pub fn find_symbol(module: &str, symbol: &crate::pe::Symbol) -> Option<(usize, usize)> {
    match symbol {
        crate::pe::Symbol::Name(name) => find(module, name),
        crate::pe::Symbol::Ordinal(ordinal) => {
            let (_, _, name) = ORDINALS.iter().find(|(owner, number, _)| *owner == module && number == ordinal)?;
            find(module, name)
        }
    }
}

/// `module` の関数 (全ての表から、表の順に)。
///
/// # 契約
/// - 前: なし
/// - 後: `module` の関数を、全ての表から表の順に @test(every_api_is_found_where_the_tables_put_it)
#[must_use]
pub fn module(module: &'static str) -> Vec<&'static Api> {
    // 閉包で選ぶ繰り返し (`filter`) は Flux が扱えないので、集めてから `retain` で残す。
    let mut found: Vec<&'static Api> = TABLES.into_iter().flatten().collect();
    found.retain(|spec| spec.module == module);
    found
}

/// 表の番号と位置の関数。
///
/// # 契約
/// - 前: なし
/// - 拒む: 表か位置が範囲の外なら `None`
/// - 後: その表のその位置の関数 @test(every_api_is_found_where_the_tables_put_it)
#[must_use]
pub fn get(table: usize, index: usize) -> Option<&'static Api> {
    TABLES.get(table).and_then(|apis| apis.get(index))
}

/// # 契約
/// - 前: なし
/// - 後: その API の、扱わない使い方 `case` での終わり
pub(crate) const fn unsupported(api: &'static str, case: &'static str) -> End {
    End::Unsupported(Unsupported::Api { api, case })
}

/// ゲストのバッファ `addr` へ `bytes` を書く。書けなければ、呼び出し元のスレッドのアクセス違反の
/// 例外 (`Err` の返事)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 全て書いた。書けなければ呼び出し元のスレッドの access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(crate) fn write_guest(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    Ok(env.mem(win.process, |mem| mem.write(Va::new(addr), bytes))?.map_err(|fault| Reply::Raise(access_violation(at.eip, fault))))
}

/// ゲストのバッファ `addr` から `N` バイトを読む。読めなければ、呼び出し元のスレッドのアクセス違反の
/// 例外 (`Err` の返事)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: `addr` からの `N` バイト。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::clock clock::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(crate) fn read_bytes<const N: usize>(win: &Windows, env: &mut Env<'_>, at: At, addr: u32) -> Result<Result<[u8; N], Reply>, End> {
    match read_vec(win, env, at, addr, N)? {
        Ok(bytes) => Ok(Ok(bytes.try_into().map_err(|_| state("読んだ長さ"))?)),
        Err(reply) => Ok(Err(reply)),
    }
}

/// ゲストのバッファ `addr` から `len` バイトを読む。読めなければ、呼び出し元のスレッドのアクセス違反の
/// 例外 (`Err` の返事)。`read_bytes` の長さのある形。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: `addr` からの `len` バイト。読めなければ呼び出し元のスレッドの access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(crate) fn read_vec(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, len: usize) -> Result<Result<Vec<u8>, Reply>, End> {
    let mut bytes = vec![0u8; len];
    Ok(env.mem(win.process, |mem| mem.read(Va::new(addr), &mut bytes))?.map(|()| bytes).map_err(|fault| Reply::Raise(access_violation(at.eip, fault))))
}

/// ゲストの `addr` から 0 で終わるバイト列を、終わりの 0 を含めて読む。読めなければ、呼び出し元の
/// スレッドのアクセス違反の例外 (`Err` の返事)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 終わりの 0 を含むバイト列。読めなければ呼び出し元のスレッドの access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない

pub(crate) fn read_cstring(win: &Windows, env: &mut Env<'_>, at: At, addr: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let read = env.mem(win.process, |mem| mem.read_c_string(Va::new(addr), usize::MAX))?;
    match read {
        Ok(Some(mut bytes)) => {
            bytes.push(0);
            Ok(Ok(bytes))
        }
        // 終わりの 0 が無い — 空間の端まで読む前に必ず障害に当たるので、ここには来ない
        Ok(None) => return Err(state("終わりの無い文字列")),
        Err(fault) => Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
    }
}

/// バイト列の `index` 番目の little-endian の i32。範囲が無ければ 0。
///
/// # 契約
/// - 前: なし
/// - 後: `index * 4` からの 4 バイトの i32。4 バイト無ければ 0 @test(sake::gdirect gdirect::the_gdirect_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::gdirect gdirect::the_gdirect_scenario_matches_windows)
pub(crate) fn le_i32_at(bytes: &[u8], index: usize) -> i32 {
    let at = index.saturating_mul(4);
    bytes.get(at..at.saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, i32::from_le_bytes)
}

/// ゲストの RECT `addr` から 4 つの語 [左, 上, 右, 下] を読む。読めなければ、呼び出し元のスレッドの
/// アクセス違反の例外 (`Err` の返事)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: [左, 上, 右, 下]。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::gdirect gdirect::the_gdirect_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(crate) fn read_rect_16(win: &Windows, env: &mut Env<'_>, at: At, addr: u32) -> Result<Result<[i32; 4], Reply>, End> {
    let bytes = match read_bytes::<16>(win, env, at, addr)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok([le_i32_at(&bytes, 0), le_i32_at(&bytes, 1), le_i32_at(&bytes, 2), le_i32_at(&bytes, 3)]))
}

/// [`read_rect_16`] と同じだが、実機の FrameRect・InvertRect・CreateRectRgnIndirect と同じく
/// +0xc (4 語目) から読む (membad プローブの framer/invertr/crri — NULL は +0xc・縁またぎは
/// +0xc の語の届く最初の不通のバイトで access violation)。残りの語の順序は測っていない。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: [左, 上, 右, 下]。読めなければ呼び出し元のスレッドの access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(crate) fn read_rect_bottom_first(win: &Windows, env: &mut Env<'_>, at: At, addr: u32) -> Result<Result<[i32; 4], Reply>, End> {
    // 4 語目を先に読む — 違反の番地が実機と同じところで起きる。
    let last = match read_bytes::<4>(win, env, at, addr.wrapping_add(12))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let rest = match read_bytes::<12>(win, env, at, addr)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let bottom = i32::from_le_bytes(last);
    Ok(Ok([le_i32_at(&rest, 0), le_i32_at(&rest, 1), le_i32_at(&rest, 2), bottom]))
}

pub(crate) const TRUE: u32 = 1;
pub(crate) const FALSE: u32 = 0;
/// 現在のプロセスと現在のスレッドを表す疑似ハンドル。
pub(super) const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
pub(super) const CURRENT_THREAD: u32 = 0xFFFF_FFFE;

const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6;
const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4;


/// 疑似ハンドルを通常のハンドルの代わりに渡された。
///
/// # 契約
/// - 前: なし
/// - 拒む: 現在のプロセスかスレッドの疑似ハンドルなら `End`
/// - 後: 疑似ハンドルでない
/// - 失敗: 何も変えない
pub(super) fn pseudo(api: &'static str, value: u32) -> Result<(), End> {
    if value == CURRENT_PROCESS || value == CURRENT_THREAD {
        return Err(unsupported(api, "現在のプロセスまたはスレッドの疑似ハンドル"));
    }
    Ok(())
}

/// # 契約
/// - 前: なし
/// - 拒む: スレッドの状態が無ければ内部の不変条件の違反
/// - 後: 呼んだスレッドの番号
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_current_thread_id(win: &mut Windows, _: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    let id = win.threads.get(&at.thread).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))?;
    Ok(Reply::Return(id))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: ゲストに見せるプロセス ID (0 でない 4 の倍数で、スレッドの ID と違う。最後のエラーは変えない) @test(sake::procid procid::the_default_host_matches_windows)
/// - 変える: なし
fn get_current_process_id(_: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(super::PROCESS_ID))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 現在のプロセスの疑似ハンドル 0xFFFFFFFF (最後のエラーは変えない) @test(sake::procid procid::the_default_host_matches_windows)
/// - 変える: なし
fn get_current_process(_: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(CURRENT_PROCESS))
}

/// # 契約
/// - 前: なし
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 標準の入力・出力・エラーのハンドル。他の番号なら ERROR_INVALID_HANDLE で INVALID_HANDLE_VALUE
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_std_handle(win: &mut Windows, env: &mut Env<'_>, at: At, [which]: [u32; 1]) -> Result<Reply, End> {
    let [input, output, error] = win.std_handles;
    let handle = match which {
        STD_INPUT_HANDLE => input,
        STD_OUTPUT_HANDLE => output,
        STD_ERROR_HANDLE => error,
        _ => return win.fail(env, at.thread, WinError::INVALID_HANDLE, INVALID_HANDLE_VALUE),
    };
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: TEB を読めなければ `End`
/// - 後: 呼んだスレッドの最後のエラー
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
fn get_last_error(win: &mut Windows, env: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(win.last_error(env, at.thread)?))
}

/// # 契約
/// - 前: なし
/// - 拒む: TEB へ書けなければ `End`
/// - 後: 最後のエラーを `code` にして 0
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn set_last_error(win: &mut Windows, env: &mut Env<'_>, at: At, [code]: [u32; 1]) -> Result<Reply, End> {
    win.set_last_error(env, at.thread, WinError(code))?;
    Ok(Reply::Return(0))
}

/// SetErrorMode: プロセスのエラーモードを `mode` にし、前の値を返す。最後のエラーは変えない
/// (guest/kmisc.golden)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: エラーモードを `mode` にし、前の値を返す
/// - 変える: win.error_mode
/// - 失敗: 何も変えない
fn set_error_mode(win: &mut Windows, _: &mut Env<'_>, _: At, [mode]: [u32; 1]) -> Result<Reply, End> {
    let before = win.error_mode;
    win.error_mode = mode;
    Ok(Reply::Return(before))
}

/// # 契約
/// - 前: なし
/// - 拒む: 終わらせる途中の失敗
/// - 後: プロセスを `code` で終わらせる答え
/// - 変える: env
/// - 失敗: 変えうる env — 終わらせる途中で止まる
fn exit_process(win: &mut Windows, env: &mut Env<'_>, at: At, [code]: [u32; 1]) -> Result<Reply, End> {
    win.exit_process(env, at.thread, code)
}

/// # 契約
/// - 前: なし
/// - 拒む: 確保の途中の失敗
/// - 後: 確保か予約した場所。できなければ最後のエラーを付けて 0
/// - 変える: env, win.allocations
/// - 失敗: 変えうる env, win.allocations — 確保の途中か、最後のエラーを書く途中で止まる
fn virtual_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [addr, size, kind, protect]: [u32; 4]) -> Result<Reply, End> {
    match win.virtual_alloc(env, addr, size, kind, protect)? {
        Ok(base) => Ok(Reply::Return(base)),
        Err(error) => win.fail(env, at.thread, error, 0),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 解放の途中の失敗
/// - 後: 解放して TRUE。できなければ最後のエラーを付けて FALSE
/// - 変える: env, win.allocations
/// - 失敗: 変えうる env, win.allocations — 解放の途中か、最後のエラーを書く途中で止まる
fn virtual_free(win: &mut Windows, env: &mut Env<'_>, at: At, [addr, size, kind]: [u32; 3]) -> Result<Reply, End> {
    match win.virtual_free(env, addr, size, kind)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => win.fail(env, at.thread, error, FALSE),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: Windows と形の違う確保やイメージの書き込めるページを問う
/// - 後: 長さが構造体より短ければ BAD_LENGTH、利用者の範囲の外なら INVALID_PARAMETER、NULL でない書けない受け取り先なら NOACCESS を付けて 0。そうでなければ答えを (NULL なら書かずに) 28 (最後のエラーは変えない) @test(sake::vquery vquery::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn virtual_query(win: &mut Windows, env: &mut Env<'_>, at: At, [addr, info, length]: [u32; 3]) -> Result<Reply, End> {
    if length < super::vm::BasicInfo::LEN {
        return win.fail(env, at.thread, WinError::BAD_LENGTH, 0);
    }
    let answer = match win.virtual_query(env, addr)? {
        Ok(answer) => answer,
        Err(error) => return win.fail(env, at.thread, error, 0),
    };
    // NULL の受け取り先は、何も書かずに成功する (guest/vquery.golden の buffer.null)。
    if info != 0 && env.mem(win.process, |mem| mem.write(Va::new(info), &answer.bytes()))?.is_err() {
        return win.fail(env, at.thread, WinError::NOACCESS, 0);
    }
    Ok(Reply::Return(super::vm::BasicInfo::LEN))
}


/// # 契約
/// - 前: なし
/// - 拒む: 権限を変える途中やメモリの操作の失敗なら `End`
/// - 後: 権限を変えて受け取り先に前の権限を書き TRUE。できなければ最後のエラーを付けて FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 権限を変える途中で止まる @test(sake::vquery vquery::the_default_host_matches_windows)
fn virtual_protect(win: &mut Windows, env: &mut Env<'_>, at: At, [addr, size, protect, old]: [u32; 4]) -> Result<Reply, End> {
    match win.virtual_protect(env, addr, size, protect)? {
        Ok(before) => {
            match write_guest(win, env, at, old, &before.to_le_bytes())? {
                Ok(()) => Ok(Reply::Return(TRUE)),
                Err(reply) => Ok(reply),
            }
        }
        Err(error) => {
            // 実機は失敗でも受け取り先へ書く: 無効な指定は 0、確定していないページは PAGE_NOACCESS。
            let reported: u32 = match error { WinError::INVALID_PARAMETER => 0, WinError::INVALID_ADDRESS => 1, _ => 0 };
            match write_guest(win, env, at, old, &reported.to_le_bytes())? {
                Ok(()) => win.fail(env, at.thread, error, FALSE),
                Err(reply) => Ok(reply),
            }
        }
    }
}

/// 同期の読み書きの、向きごとに違う部分。
enum Request {
    Read { buffer: Va, len: u32 },
    Write { data: Vec<u8> },
}

/// # 契約
/// - 前: なし
/// - 拒む: `transfer` の拒むもの
/// - 後: 読み出しの要求を出してスレッドを待たせる答え (他は `transfer` の答え)
/// - 変える: env, win.files, win.transfers
/// - 失敗: 変えうる env, win.files, win.transfers — `transfer` の失敗
fn read_file(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, buffer, len, count, overlapped]: [u32; 5]) -> Result<Reply, End> {
    transfer(win, env, at, "ReadFile", [handle, buffer, len, count, overlapped], Access::Write)
}

/// # 契約
/// - 前: なし
/// - 拒む: `transfer` の拒むもの
/// - 後: 書き込みの要求を出してスレッドを待たせる答え (他は `transfer` の答え)
/// - 変える: env, win.files, win.transfers
/// - 失敗: 変えうる env, win.files, win.transfers — `transfer` の失敗
fn write_file(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, buffer, len, count, overlapped]: [u32; 5]) -> Result<Reply, End> {
    transfer(win, env, at, "WriteFile", [handle, buffer, len, count, overlapped], Access::Read)
}

/// `ReadFile` (`buffer_access` が書き込み) と `WriteFile` (読み出し)。
///
/// # 契約
/// - 前: なし
/// - 拒む: OVERLAPPED、転送量の出力先が無い、疑似ハンドル、コンソールの出力からの読み出しかコンソールの入力、同じファイルへの同時の同期読み書きなら `End`。ファイルかスレッドの状態が無いか、要求の前に終端が届けば内部の不変条件の違反
/// - 後: 転送量を 0 にしてから、無いハンドル・ファイルでないハンドルは ERROR_INVALID_HANDLE、許されない向きは ERROR_ACCESS_DENIED、触れないバッファは ERROR_NOACCESS で FALSE。長さ 0 なら TRUE。他は待機を登録してから要求を出し、ファイルの要求を数えてスレッドを待たせる
/// - 変える: env, win.files, win.transfers
/// - 失敗: 変えうる env, win.files, win.transfers — 転送量を 0 にした後で拒むか、待機を登録した後で要求を出す途中で止まる
/// - 順序: 転送量を 0 にしてからハンドルを確かめ、バッファを確かめてから待機を登録し、その後で要求を出す
fn transfer(
    win: &mut Windows,
    env: &mut Env<'_>,
    at: At,
    api: &'static str,
    [handle, buffer, len, count, overlapped]: [u32; 5],
    buffer_access: Access,
) -> Result<Reply, End> {
    let reading = buffer_access == Access::Write;
    if overlapped != 0 {
        return Err(unsupported(api, "OVERLAPPED の指定"));
    }
    if count == 0 {
        return Err(unsupported(api, "OVERLAPPED も転送量の出力先も無い呼び出し"));
    }
    pseudo(api, handle)?;
    // 転送量は、要求を出す前に呼び出し元のスレッドの中で 0 にする。
    let count = Va::new(count);
    if let Err(fault) = env.mem(win.process, |mem| mem.write_u32(count, 0))? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let Some(object) = win.handles.get(Handle(handle)) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    };
    let (file, stream) = match object {
        Object::File(key) => (Some(key), None),
        Object::ConsoleOutput(stream) if !reading => (None, Some(stream)),
        Object::ConsoleOutput(_) => return Err(unsupported(api, "コンソールの出力からの読み出し")),
        Object::ConsoleInput => return Err(unsupported(api, "コンソールの入力")),
        // 実機のデバイス (NUL など): 読めば終端 (0 バイトで TRUE)、書けば捨てる (len を返して TRUE)。
        Object::Device => {
            let written = if reading { 0 } else { len };
            if let Err(fault) = env.mem(win.process, |mem| mem.write_u32(count, written))? {
                return Ok(Reply::Raise(access_violation(at.eip, fault)));
            }
            return Ok(Reply::Return(TRUE));
        }
        // 実機はレジストリのキーを表に無いハンドルと同じく ERROR_INVALID_HANDLE で失敗させる (membad プローブのキーの型混線)。
        Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Key(..) => return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE),
    };
    let file_state = match file {
        Some(key) => {
            let open = win.files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
            let allowed = if reading { open.readable() } else { open.writable() };
            if !allowed {
                return win.fail(env, at.thread, WinError::ACCESS_DENIED, FALSE);
            }
            if open.busy() {
                return Err(unsupported(api, "同じファイルへの同時の同期読み書き"));
            }
            Some((key, open.token(), open.position()))
        }
        None => None,
    };
    if len == 0 {
        return Ok(Reply::Return(TRUE));
    }
    // カーネルは要求を受け付ける前にバッファの全体を確かめ、触れなければエラーを返す。
    let buffer = Va::new(buffer);
    let request = if reading {
        if env.mem(win.process, |mem| mem.probe(buffer, host_len(len), Access::Write))?.is_err() {
            return win.fail(env, at.thread, WinError::NOACCESS, FALSE);
        }
        Request::Read { buffer, len }
    } else {
        let mut data = vec![0u8; host_len(len)];
        if env.mem(win.process, |mem| mem.read(buffer, &mut data))?.is_err() {
            return win.fail(env, at.thread, WinError::NOACCESS, FALSE);
        }
        Request::Write { data }
    };
    let (outgoing, direction) = match (request, file_state, stream) {
        (Request::Read { buffer, len }, Some((_, token, offset)), _) => {
            (Outgoing::Storage(Transfer::Read { file: token, offset, len }), Direction::Read { buffer })
        }
        (Request::Write { data }, Some((_, token, offset)), _) => {
            (Outgoing::Storage(Transfer::Write { file: token, offset, data: crate::host::Payload::new(data) }), Direction::Write)
        }
        (Request::Write { data }, None, Some(stream)) => (Outgoing::Console { stream, data }, Direction::Write),
        (Request::Read { .. } | Request::Write { .. }, None, _) => return Err(state("転送先の無い要求")),
    };
    let io_done = win.threads.get(&at.thread).ok_or(state("スレッドの状態が無い"))?.io_done;
    let io = match or_limit(env.kernel.prepare_io(win.process, IoLinks::NONE.with_notify(io_done)))? {
        Ok(io) => io,
        Err(_) => return win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, FALSE),
    };
    // 待機を先に登録する。登録できなければ、要求はまだ出していないので取り下げられる。
    match or_limit(env.kernel.wait(at.thread, &[io_done], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => {}
        Ok(WaitStart::Done(_)) => return Err(state("終端の通知が要求の前に届いている")),
        Err(_) => {
            env.kernel.release_io(io)?;
            return win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, FALSE);
        }
    }
    env.send(io, outgoing);
    env.kernel.issue_io(io)?;
    let file = file_state.map(|(key, _, _)| key);
    if let Some(key) = file {
        win.files.begin(key);
    }
    win.transfers.insert(io, at.thread);
    Ok(Reply::Block(Pending::Transfer { io, direction, file, count, error: None, fault: None, settled: false }))
}

/// 名前つきイベントの状態。名前の表は保持ではなく、最後のハンドルが閉じると消える。
#[derive(Debug, Default)]
pub(crate) struct Events {
    /// イベントの ObjectId から名前とハンドルの数へ。
    named: BTreeMap<kome::ObjectId, NamedEvent>,
    /// 名前から ObjectId へ。
    names: BTreeMap<Vec<u8>, kome::ObjectId>,
}

/// 一つの名前つきイベント。
#[derive(Debug)]
struct NamedEvent {
    /// 名前 (終わりの 0 を含めない)。
    name: Vec<u8>,
    /// 開いているハンドルの数。
    handles: u32,
}

impl Events {
    /// 名前 `name` のイベント。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 名前の表にあればその ObjectId、無ければ None
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn named(&self, name: &[u8]) -> Option<kome::ObjectId> {
        self.names.get(name).copied()
    }

    /// `object` のハンドルを一つ増やしたことを数える。
    ///
    /// # 契約
    /// - 前: `object` は名前つきイベント @caller
    /// - 拒む: 状態が無いか数が溢れれば `state` の失敗
    /// - 後: ハンドルの数が一つ増える
    /// - 変える: self.named
    /// - 失敗: 何も変えない
    fn opened(&mut self, object: kome::ObjectId) -> Result<(), End> {
        let event = self.named.get_mut(&object).ok_or(state("開いたイベントの状態が無い"))?;
        event.handles = event.handles.checked_add(1).ok_or(state("イベントのハンドルの数"))?;
        Ok(())
    }

    /// 新しい名前つきイベントを登録する。
    ///
    /// # 契約
    /// - 前: `object` の最初のハンドルは表に入れた @caller
    /// - 拒む: なし
    /// - 後: 名前から object を引け、ハンドルの数は 1
    /// - 変える: self.named, self.names
    /// - 失敗: 何も変えない
    fn insert(&mut self, name: Vec<u8>, object: kome::ObjectId) {
        self.names.insert(name.clone(), object);
        self.named.insert(object, NamedEvent { name, handles: 1 });
    }

    /// ハンドルを一つ閉じたことを数え、最後なら名前を消す。合図そのものは caller が放す。
    ///
    /// # 契約
    /// - 前: `object` のハンドルは表から外した @caller
    /// - 拒む: 状態や数が合わなければ `state` の失敗
    /// - 後: 名前つきならハンドルの数が一つ減り、0 なら名前の登録が無くなる
    /// - 変える: self.named, self.names
    /// - 失敗: 何も変えない
    pub(crate) fn closed(&mut self, object: kome::ObjectId) -> Result<(), End> {
        let Some(event) = self.named.get_mut(&object) else { return Ok(()); };
        let handles = event.handles.checked_sub(1).ok_or(state("イベントのハンドルの数"))?;
        if handles != 0 {
            event.handles = handles;
            return Ok(());
        }
        let Some(event) = self.named.remove(&object) else { return Err(state("数えた後でイベントの状態が無い")); };
        self.names.remove(&event.name);
        Ok(())
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: セキュリティ属性の指定か `read_name` の拒む名前なら `End`。ハンドルが尽きれば (イベントを放してから) `Limit`
/// - 後: 同じ名前のイベントがあれば新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS。無ければ手動か自動の、初めの状態のイベントを作ってハンドルを返す (最後のエラーは 0)。kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES で 0
/// - 変える: env, win
/// - 失敗: 変えうる env — イベントを作った後でハンドルが尽きれば放してから止まる。最後のエラーを書く途中で止まる
fn create_event_a(win: &mut Windows, env: &mut Env<'_>, at: At, [security, manual, initial, name]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "CreateEventA";
    // 実機はセキュリティ属性を受け付けて作る (membad プローブの secattr.valid)。属性は無視する。
    let _ = security;
    let name = match read_name(win, env, at, API, name)? {
        Ok(Name::Null) | Ok(Name::Empty) => None,
        Ok(Name::Text(text)) => Some(text),
        // 実機は限界を超える名前を graceful に失敗させる (membad プローブの mutex.len33000)。
        Ok(Name::TooLong) => return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0),
        Err(reply) => return Ok(reply),
    };
    if let Some(object) = name.as_deref().and_then(|name| win.events.named(name)) {
        match or_limit(env.kernel.retain_object(win.process, object))? {
            Ok(()) => {}
            Err(_) => return win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, 0),
        }
        let Some(handle) = win.handles.insert(Object::Event(object)) else {
            env.kernel.release_object(win.process, object)?;
            return Err(End::Limit(Resource::HostMemory));
        };
        win.events.opened(object)?;
        win.set_last_error(env, at.thread, WinError::ALREADY_EXISTS)?;
        return Ok(Reply::Return(handle.0));
    }
    let mode = if manual != 0 { SignalMode::Keep } else { SignalMode::Consume };
    let spec = SignalSpec::new(mode, 1).starting_at(u64::from(initial != 0));
    let made = signal_handle(win, env, at, spec, Object::Event)?;
    if let (Some(name), Reply::Return(handle)) = (name, &made) {
        let object = match win.handles.get(Handle(*handle)) {
            Some(Object::Event(object)) => Some(object),
            _ => None,
        };
        if let Some(object) = object {
            win.events.insert(name, object);
        }
    }
    Ok(made)
}

/// kome の合図を作り、`wrap` で包んだハンドルを返す (イベントとセマフォ)。
///
/// # 契約
/// - 前: なし
/// - 拒む: ハンドルが尽きれば `Limit`
/// - 後: 合図を作ってハンドルを返し、最後のエラーを 0 にする。合図を作れなければ ERROR_NO_SYSTEM_RESOURCES で NULL
/// - 変える: env, win
/// - 失敗: 変えうる env — ハンドルが尽きれば作った合図を放してから止まる
pub(super) fn signal_handle(win: &mut Windows, env: &mut Env<'_>, at: At, spec: SignalSpec, wrap: fn(kome::ObjectId) -> Object) -> Result<Reply, End> {
    let object = match or_limit(env.kernel.create_object(win.process, spec))? {
        Ok(object) => object,
        Err(_) => return win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, 0),
    };
    let Some(handle) = win.handles.insert(wrap(object)) else {
        env.kernel.release_object(win.process, object)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: 疑似ハンドルか、kome の失敗なら `End`
/// - 後: イベントなら印を立てて TRUE。他は ERROR_INVALID_HANDLE で FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 印を立てるか最後のエラーを書く途中で止まる
fn set_event(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    // 実機は疑似ハンドルを表に無いハンドルと同じく ERROR_INVALID_HANDLE で失敗させる (membad プローブの疑似ハンドル族)。
    match win.handles.get(Handle(handle)) {
        Some(Object::Event(object)) => {
            env.kernel.signal(win.process, object, SignalOp::Set(1))?;
            Ok(Reply::Return(TRUE))
        }
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Device | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Key(..)) | None => {
            win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE)
        }
    }
}

/// 今から `millis` ミリ秒後の期限 (INFINITE なら無し)。
///
/// # 契約
/// - 前: なし
/// - 後: INFINITE か今の時刻に足せなければ `Deadline::Never`、他は今から `millis` ミリ秒後
pub(super) fn deadline_after(env: &Env<'_>, millis: u32) -> Deadline {
    if millis == INFINITE {
        return Deadline::Never;
    }
    let span = Duration::from_nanos(u64::from(millis).saturating_mul(1_000_000));
    env.kernel.now().checked_add(span).map_or(Deadline::Never, Deadline::At)
}

/// # 契約
/// - 前: なし
/// - 拒む: 疑似ハンドル、ファイルとコンソールのハンドルの待機なら `End`。スレッドのハンドルに記録が無ければ内部の不変条件の違反
/// - 後: イベントとスレッドは待ち (済めば WAIT_OBJECT_0 か WAIT_TIMEOUT、まだなら待たせる)、ミューテックスはその待ちへ渡す。無いハンドルなら ERROR_INVALID_HANDLE で WAIT_FAILED
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 待ちを始める途中か、最後のエラーを書く途中で止まる
fn wait_for_single_object(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, millis]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "WaitForSingleObject";
    // 実機は疑似ハンドルを表に無いハンドルと同じく ERROR_INVALID_HANDLE で失敗させる (membad プローブの疑似ハンドル族)。
    let deadline = deadline_after(env, millis);
    let object = match win.handles.get(Handle(handle)) {
        Some(Object::Event(object) | Object::Semaphore(object)) => object,
        Some(Object::Thread(id)) => win.records.exit(id).ok_or(state("スレッドのハンドルに記録が無い"))?,
        Some(Object::Mutex(key)) => return super::mutex::wait(win, env, at, key, deadline),
        Some(Object::File(_) | Object::Device | Object::ConsoleInput | Object::ConsoleOutput(_)) => {
            return Err(unsupported(API, "ファイルとコンソールのハンドルの待機"));
        }
        Some(Object::Key(..)) => return win.fail(env, at.thread, WinError::INVALID_HANDLE, WAIT_FAILED),
        Some(Object::Process(_)) => return Err(unsupported(API, "プロセスのハンドルの待機")),
        None => return win.fail(env, at.thread, WinError::INVALID_HANDLE, WAIT_FAILED),
    };
    match or_limit(env.kernel.wait(at.thread, &[object], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Done(outcome)) => Ok(Reply::Return(super::wait_value(outcome)?)),
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Wait)),
        Err(_) => win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, WAIT_FAILED),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: セキュリティ属性か CREATE_SUSPENDED の他の作成のフラグなら `End`。ハンドルが尽きれば `Limit`。作ったスレッドの記録が無ければ内部の不変条件の違反
/// - 後: スレッドを (CREATE_SUSPENDED なら止めて) 作ってハンドルを返し、求めれば ID を書く (書けなければスレッドは動いたまま access violation)。作れなければ ERROR_NOT_ENOUGH_MEMORY で 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — スレッドを作った後でハンドルが尽きるか ID を書けずに止まる
/// - 順序: スレッドを作ってからハンドルを作り、その後で ID を書く
fn create_thread(
    win: &mut Windows,
    env: &mut Env<'_>,
    at: At,
    [security, stack, start, parameter, flags, id_out]: [u32; 6],
) -> Result<Reply, End> {
    const API: &str = "CreateThread";
    // 実機はセキュリティ属性を受け付けて作る (membad プローブの secattr.valid)。属性は無視する。
    let _ = security;
    let begin = match flags {
        0 => kome::Start::Ready,
        CREATE_SUSPENDED => kome::Start::Suspended,
        _ => return Err(unsupported(API, "CREATE_SUSPENDED の他の作成フラグ")),
    };
    let stack = if stack == 0 { win.default_stack } else { stack };
    let id = match win.spawn(env, Va::new(start), parameter, stack, crate::win::TlsReason::ThreadAttach, begin)? {
        Ok(id) => id,
        Err(_) => return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0),
    };
    let handle = win.handles.insert(Object::Thread(id)).ok_or(End::Limit(Resource::HostMemory))?;
    win.records.open_handle(id).ok_or(state("作ったスレッドの記録が無い"))?;
    if id_out != 0 {
        // ID は作成の後に呼び出し元のスレッドの中で書く。書けなければ、スレッドは動いたまま例外になる。
        if let Err(fault) = env.mem(win.process, |mem| mem.write_u32(Va::new(id_out), id))? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
    }
    Ok(Reply::Return(handle.0))
}

/// CreateThread の CREATE_SUSPENDED。
pub(super) const CREATE_SUSPENDED: u32 = 0x4;

/// # 契約
/// - 前: なし
/// - 拒む: 疑似ハンドルなら `End`。スレッドのハンドルに記録が無ければ内部の不変条件の違反
/// - 後: 終了コード (まだ動いていれば STILL_ACTIVE) を書いて TRUE。書けなければ access violation。スレッドでなければ ERROR_INVALID_HANDLE で FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_exit_code_thread(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, code_out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetExitCodeThread";
    // 実機は疑似ハンドルを表に無いハンドルと同じく ERROR_INVALID_HANDLE で失敗させる (membad プローブの疑似ハンドル族)。
    let id = match win.handles.get(Handle(handle)) {
        Some(Object::Thread(id)) => id,
        Some(Object::Event(_) | Object::File(_) | Object::Device | Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Key(..)) | None => {
            return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
        }
    };
    let code = win.records.code(id).ok_or(state("スレッドのハンドルに記録が無い"))?.unwrap_or(STILL_ACTIVE);
    // 問い合わせの結果は、呼び出し元のスレッドの中で出力先へ写す。
    if let Err(fault) = env.mem(win.process, |mem| mem.write_u32(Va::new(code_out), code))? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    Ok(Reply::Return(TRUE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_within_a_module() {
        for (index, api) in APIS.iter().enumerate() {
            let later = APIS.iter().skip(index.saturating_add(1));
            assert!(later.clone().all(|other| other.module != api.module || other.name != api.name), "{}", api.name);
            assert!(usize::from(api.args) <= MAX_ARGS, "{}", api.name);
        }
    }

    #[test]
    fn every_api_is_found_where_the_tables_put_it() {
        let all: Vec<(usize, usize, &Api)> = TABLES.iter().enumerate().flat_map(|(table, apis)| apis.iter().enumerate().map(move |(index, api)| (table, index, api))).collect();
        for &(table, index, api) in &all {
            assert!(get(table, index).is_some_and(|got| core::ptr::eq(got, api)), "{}", api.name);
            let first = all.iter().find(|(_, _, other)| other.module == api.module && other.name == api.name).map(|(table, index, _)| (*table, *index));
            assert_eq!(find(api.module, api.name), first, "{}", api.name);
            let listed: Vec<*const Api> = module(api.module).into_iter().map(core::ptr::from_ref).collect();
            let expected: Vec<*const Api> = all.iter().filter(|(_, _, other)| other.module == api.module).map(|(_, _, other)| core::ptr::from_ref(*other)).collect();
            assert_eq!(listed, expected, "{}", api.module);
        }
        assert!(get(TABLES.len(), 0).is_none());
        assert!(find("kernel32", "NoSuchFunction").is_none());
    }

    #[test]
    fn every_ordinal_names_an_api() {
        for (module, ordinal, name) in ORDINALS {
            assert_eq!(find_symbol(module, &crate::pe::Symbol::Ordinal(ordinal)), find(module, name), "{module} #{ordinal}");
            assert!(find(module, name).is_some(), "{module}!{name}");
        }
        assert!(find_symbol("oleaut32", &crate::pe::Symbol::Ordinal(1)).is_none());
    }

}
