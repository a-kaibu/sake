//! ファイルの位置と長さ (kernel32 の `SetFilePointer`・`SetFilePointerEx`・`GetFileSize`・`GetFileSizeEx`・`GetFileType`)。
//!
//! 位置は開いたファイルごと、長さは同じファイルを開いた全てのハンドルで共有する
//! ([`crate::svc::files::Files`])。終わりより先へ動かしてもよく、書けばそこまで長さが伸びる
//! (guest/seek.golden)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::{Reply, state};
use crate::end::End;
use crate::guest::Va;
use crate::svc::files::FileKey;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::pipe::EndKey;

/// ファイルの位置と長さの関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "SetFilePointer", set_file_pointer),
    api!(Kernel32, "SetFilePointerEx", set_file_pointer_ex),
    api!(Kernel32, "GetFileSize", get_file_size),
    api!(Kernel32, "GetFileSizeEx", get_file_size_ex),
    api!(Kernel32, "GetFileType", get_file_type),
];

/// `SetFilePointer` と `GetFileSize` の失敗の値 (INVALID_SET_FILE_POINTER・INVALID_FILE_SIZE)。
const INVALID: u32 = 0xFFFF_FFFF;
/// 動かし方。
const FILE_BEGIN: u32 = 0;
const FILE_CURRENT: u32 = 1;
const FILE_END: u32 = 2;
/// `GetFileType` の値。
const FILE_TYPE_UNKNOWN: u32 = 0;
const FILE_TYPE_DISK: u32 = 1;
const FILE_TYPE_CHAR: u32 = 2;
const FILE_TYPE_PIPE: u32 = 3;

/// 位置と長さを扱えるハンドルの指すファイル。扱えなければ、ゲストへ返す失敗か止める理由。
#[derive(Clone, Copy, Debug)]
pub(super) enum Target {
    /// ファイル。
    File(FileKey),
    /// パイプの端 (位置は覚えるだけで、読み書きは見ない)。
    Pipe(EndKey),
    /// NUL の装置 (同じく覚えるだけで、長さは 0)。
    Null,
    Fail(WinError),
}

/// ハンドルの指すファイル。
///
/// # 契約
/// - 拒む: ファイルを指すハンドルの登録が無ければ `state` の失敗。コンソールのハンドルと、読み書きの途中のファイルは `Unsupported`
/// - 後: ファイルなら `Target::File`、パイプの端なら `Target::Pipe`、NUL なら `Target::Null`、イベント・スレッド・mutex・無効なハンドルなら `Target::Fail(ERROR_INVALID_HANDLE)` @test(sake::guests seek::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<Target, End>)]
pub(super) fn target(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Target, End> {
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::File(key)) => {
            let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
            if open.busy() {
                return Err(unsupported(api, Kernel32Case::ConcurrentSyncReadWrite));
            }
            Ok(Target::File(key))
        }
        Some(Object::Pipe(end)) => {
            if ctx.dll().pipes.busy(end) {
                return Err(unsupported(api, Kernel32Case::ConcurrentSyncReadWrite));
            }
            if ctx.dll().pipes.extent(end).is_none() {
                return Err(unsupported(api, Kernel32Case::CutPipe));
            }
            Ok(Target::Pipe(end))
        }
        Some(Object::Null) => Ok(Target::Null),
        Some(Object::ConsoleOutput(_)) => Err(unsupported(api, Kernel32Case::ConsoleHandle)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Socket(_)) => Err(unsupported(api, Kernel32Case::SocketHandle)),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => Ok(Target::Fail(WinError::INVALID_HANDLE)),
    }
}

/// 32 ビットの二つの半分を 64 ビットにする。
///
/// # 契約
/// - 後: `high` を上の 32 ビット、`low` を下の 32 ビットにした値 @test(sake::guests seek::the_default_host_matches_windows)
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32, u32) -> u64)]
fn join(low: u32, high: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

/// 64 ビットを下と上の 32 ビットに分ける。
///
/// # 契約
/// - 後: 下と上の 32 ビット。`join(split(v)) == v` @test(sake::guests seek::the_default_host_matches_windows)
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u64) -> (u32, u32))]
pub(super) fn split(value: u64) -> (u32, u32) {
    let low = u32::try_from(value & 0xFFFF_FFFF).unwrap_or(u32::MAX);
    let high = u32::try_from(value >> 32).unwrap_or(u32::MAX);
    (low, high)
}

/// 位置を動かし、新しい位置の下の半分を返す (`SetFilePointer`)。
///
/// # 契約
/// - 拒む: [`move_pointer`] の拒むもの
/// - 後: [`move_pointer`] の答え @test(sake::guests seek::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`move_pointer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_file_pointer(ctx: &mut Ctx<'_, '_, Kernel32>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    move_pointer(ctx, "SetFilePointer", args)
}

/// 位置を動かし、新しい位置の下の半分を返す (`SetFilePointer` と、上の半分の指し先の無い `_llseek`)。
///
/// # 契約
/// - 拒む: [`target`] の拒むものと、ゲストのメモリを扱えないこと
/// - 後: 新しい位置が 0 以上で (上の半分の指し先が無ければ 4 GiB 未満で) あれば位置を動かし、下の半分を返す (最後のエラーは、下の半分が INVALID_SET_FILE_POINTER と同じ値のときだけ 0 にし、他は変えない)。そうでなければ位置を動かさず INVALID_SET_FILE_POINTER と最後のエラー @test(sake::guests seek::the_default_host_matches_windows) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を動かした後で、上の半分か最後のエラーをゲストのメモリへ書けずに例外か止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn move_pointer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (handle, low, high_at, method): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    let target = target(ctx, api, handle)?;
    if let Target::Fail(error) = target {
        return ctx.fail(error, INVALID);
    }
    // 上の半分の指し先が無ければ、下の半分を符号つきの 32 ビットとして読む。
    let distance = if high_at == 0 {
        i64::from(i32::from_ne_bytes(low.to_ne_bytes()))
    } else {
        match abi::read_value::<u32>(ctx.process(), ctx.env(), Va::new(high_at)).or_fault()? {
            Ok(high) => i64::from_ne_bytes(join(low, high).to_ne_bytes()),
            Err(fault) => return Ok(Reply::Raise(crate::win::access_violation(at.eip, fault))),
        }
    };
    let position = match reach(ctx, target, distance, method)? {
        Ok(position) => position,
        Err(error) => return ctx.fail(error, INVALID),
    };
    let (new_low, new_high) = split(position);
    if high_at == 0 && new_high != 0 {
        // 上の半分を返せないので失敗にし、位置を動かさない。
        return ctx.fail(WinError::INVALID_PARAMETER, INVALID);
    }
    go(ctx, target, position);
    if high_at != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(high_at), &new_high.to_le_bytes())?
    {
        return Ok(reply);
    }
    // 成功は最後のエラーを変えない (guest/seek.golden の error の行)。ただし下の半分が
    // INVALID_SET_FILE_POINTER と同じ値なら、失敗と見分けられるよう 0 にする (high.negative.error)。
    if new_low == INVALID {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(new_low))
}

/// 位置 `origin` から `distance` 動いた位置。
///
/// # 契約
/// - 拒む: 0 より前か、符号つきの 64 ビットに収まらない位置なら `None` @kani(seek_moves_within_signed_positions)
/// - 後: `origin` に `distance` を足した位置 @kani(seek_moves_within_signed_positions)
///
/// 篩型で絞らない: 収まりは符号つきと符号なしの混ざった和の性質で、Kani で 64 ビットの全域を確かめる
#[flux_rs::spec(fn(u64, i64) -> Option<u64>)]
const fn moved(origin: u64, distance: i64) -> Option<u64> {
    match origin.checked_add_signed(distance) {
        Some(position) if position.cast_signed() >= 0 => Some(position),
        Some(_) | None => None,
    }
}

/// 相手の今の位置と長さ。
///
/// # 契約
/// - 拒む: 無いファイルかパイプなら `End`
/// - 後: ファイルは位置と全てのハンドルで共有する長さ、パイプの端は [`Pipes::extent`]、NUL は位置と 0。扱えないハンドルはその最後のエラー @test(sake::guests seek::the_default_host_matches_windows) @test(sake::guests nuldevice::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と長さはどの値でも (移すだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, Target) -> Result<Result<(u64, u64), WinError>, End>)]
fn extent(ctx: &Ctx<'_, '_, Kernel32>, target: Target) -> Result<Result<(u64, u64), WinError>, End> {
    Ok(Ok(match target {
        Target::File(key) => {
            let position = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?.position();
            (position, ctx.core().files.length(key).ok_or(state("ファイルの長さが無い"))?)
        }
        Target::Pipe(end) => ctx.dll().pipes.extent(end).ok_or(state("ハンドルの指すパイプが無い"))?,
        Target::Null => (ctx.dll().null_position, 0),
        Target::Fail(error) => return Ok(Err(error)),
    }))
}

/// 相手の位置を `position` にする。
///
/// # 契約
/// - 後: その相手の位置だけが変わる (扱えないハンドルは何もしない) @test(sake::guests seek::the_default_host_matches_windows) @test(sake::guests nuldevice::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 位置はどの値でも (移すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Target, u64))]
fn go(ctx: &mut Ctx<'_, '_, Kernel32>, target: Target, position: u64) {
    match target {
        Target::File(key) => ctx.parts().1.files.seek(key, position),
        Target::Pipe(end) => ctx.dll_mut().pipes.seek(end, position),
        Target::Null => ctx.dll_mut().null_position = position,
        Target::Fail(_) => {}
    }
}

/// 相手 `target` の `method` の始まりから `distance` 動いた位置 (まだ動かさない)。
///
/// # 契約
/// - 拒む: [`extent`] の拒むもの
/// - 後: FILE_BEGIN・FILE_CURRENT・FILE_END の始まりに `distance` を足した位置。扱えないハンドルはその最後のエラー、他の始まりは ERROR_INVALID_PARAMETER、[`moved`] の拒む位置 (0 より前、符号つきの 64 ビットの外) は ERROR_NEGATIVE_SEEK @test(sake::guests seek::the_default_host_matches_windows) @test(sake::guests seekex::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, Target, i64, u32) -> Result<Result<u64, WinError>, End>)]
fn reach(ctx: &Ctx<'_, '_, Kernel32>, target: Target, distance: i64, method: u32) -> Result<Result<u64, WinError>, End> {
    let (position, length) = match extent(ctx, target)? {
        Ok(extent) => extent,
        Err(error) => return Ok(Err(error)),
    };
    let origin = match method {
        FILE_BEGIN => 0,
        FILE_CURRENT => position,
        FILE_END => length,
        _ => return Ok(Err(WinError::INVALID_PARAMETER)),
    };
    Ok(moved(origin, distance).ok_or(WinError::NEGATIVE_SEEK))
}

/// 位置を 64 ビットで動かし、`out` が NULL でなければ新しい位置を書く (`SetFilePointerEx`)。
///
/// # 契約
/// - 拒む: [`target`] の拒むものと、ゲストのメモリを扱えないこと
/// - 後: [`reach`] の位置に動かし、指し先があれば 64 ビットで書いて TRUE (最後のエラーは変えない)。[`reach`] の失敗はその最後のエラーで FALSE、位置は動かさず指し先も書かない @test(sake::guests seekex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を動かした後で、指し先に書けずに例外か止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_file_pointer_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, low, high, out, method): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let target = target(ctx, "SetFilePointerEx", handle)?;
    let position = match reach(ctx, target, i64::from_ne_bytes(join(low, high).to_ne_bytes()), method)? {
        Ok(position) => position,
        Err(error) => return ctx.fail(error, FALSE),
    };
    go(ctx, target, position);
    if out != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(out), &position.to_le_bytes())?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// ファイルの長さ。扱えないハンドルならゲストへの失敗。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: ファイルの、全てのハンドルで共有する長さ。ファイルでないハンドルは `Err(ERROR_INVALID_HANDLE)` @test(sake::guests seek::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<Result<u64, WinError>, End>)]
fn length(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Result<u64, WinError>, End> {
    Ok(extent(ctx, target(ctx, api, handle)?)?.map(|(_, length)| length))
}

/// 長さの下の半分を返し、上の半分を書く。
///
/// # 契約
/// - 拒む: [`target`] の拒むものと、ゲストのメモリを扱えないこと
/// - 後: 長さの下の半分を返し、指し先があれば上の半分を書く (最後のエラーは変えない)。ファイルでなければ INVALID_FILE_SIZE と ERROR_INVALID_HANDLE @test(sake::guests seek::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 上の半分を書きかけて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_file_size(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, high_at): (u32, u32)) -> Result<Reply, End> {
    let len = match length(ctx, "GetFileSize", handle)? {
        Ok(len) => len,
        Err(error) => return ctx.fail(error, INVALID),
    };
    let (low, high) = split(len);
    if high_at != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(high_at), &high.to_le_bytes())?
    {
        return Ok(reply);
    }
    // 成功は最後のエラーを変えない (guest/seek.golden の size.error)。
    Ok(Reply::Return(low))
}

/// 長さを 64 ビットで書く。
///
/// # 契約
/// - 拒む: [`target`] の拒むものと、ゲストのメモリを扱えないこと
/// - 後: 長さを書いて TRUE を返す (最後のエラーは変えない)。ファイルでなければ FALSE と ERROR_INVALID_HANDLE @test(sake::guests seek::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長さを書きかけて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_file_size_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, size_at): (u32, u32)) -> Result<Reply, End> {
    let len = match length(ctx, "GetFileSizeEx", handle)? {
        Ok(len) => len,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if let Err(reply) = ctx.write_or_raise(Va::new(size_at), &len.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// ハンドルの種類。
///
/// # 契約
/// - 拒む: ゲストのメモリを扱えないこと
/// - 後: ファイルは FILE_TYPE_DISK、NUL は FILE_TYPE_CHAR、パイプの端と標準出力と標準エラーは FILE_TYPE_PIPE、他のハンドル (イベント・スレッド・無効なハンドル) は FILE_TYPE_UNKNOWN と ERROR_INVALID_HANDLE @test(sake::guests seek::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーをゲストのメモリへ書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_file_type(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    match file_type(ctx.core().handles.get(Handle(handle))).map_err(|case| unsupported("GetFileType", case))? {
        Some(kind) => Ok(Reply::Return(kind)),
        None => ctx.fail(WinError::INVALID_HANDLE, FILE_TYPE_UNKNOWN),
    }
}

/// ハンドルの指すもの `object` のファイルの種類。
///
/// 標準出力と標準エラーはホストが受け取る流れで、端末ではない (Windows で出力を別のプロセスかファイルへ渡したときと同じく、
/// C のランタイムは緩衝して書く。guest/stdio.golden の stdout の行)。
///
/// # 契約
/// - 拒む: 他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション) は Windows で測っていない
/// - 後: ファイルは FILE_TYPE_DISK、NUL は FILE_TYPE_CHAR、パイプの端と標準出力と標準エラーは FILE_TYPE_PIPE。他のものと無いハンドルは `None` @kani(file_types) @test(sake::guests nuldevice::the_default_host_matches_windows) @test(sake::guests stdinpipe::the_default_host_matches_windows)
#[flux_rs::sig(fn(Option<Object>) -> Result<Option<u32{v: v <= 3}>, Kernel32Case>)]
const fn file_type(object: Option<Object>) -> Result<Option<u32>, Kernel32Case> {
    match object {
        Some(Object::File(_)) => Ok(Some(FILE_TYPE_DISK)),
        Some(Object::Null) => Ok(Some(FILE_TYPE_CHAR)),
        Some(Object::Pipe(_) | Object::ConsoleOutput(_)) => Ok(Some(FILE_TYPE_PIPE)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Socket(_)) => Err(Kernel32Case::SocketHandle),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => Ok(None),
    }
}

#[cfg(kani)]
mod proofs;
