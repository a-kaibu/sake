//! 位置を渡す読み書き (ReadFile・WriteFile の OVERLAPPED) と、FILE_FLAG_OVERLAPPED で開いたファイル、
//! `SetFileCompletionNotificationModes`。
//!
//! Windows 実機 (guest/asyncio.golden) では、中身が記憶にあるファイルの転送は呼び出しが戻る時に済んでいて、FILE_FLAG_OVERLAPPED の
//! ファイルの読み込みだけが ERROR_IO_PENDING で答える。ここでも記憶域の転送が済むまで呼んだスレッドを待たせ、済んだ結果
//! (OVERLAPPED の欄・イベント・ファイルの合図・完了ポートの通知) を書いてから、実機と同じ答えで戻す。

#[cfg(kani)]
mod proofs;

use sake::win::args::Flags;
use kome::{ObjectId, SignalMode, SignalSpec};
use sake_cpu::exec::Access;
use sake::end::{End, or_limit};
use sake::guest::{Va, host_len};
use sake::host::Transfer;
use sake::svc::files::{FileKey, Span, Usage};
use sake::win::{Outgoing, Pending, Reply, abi, state};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::{Side, WinError};
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::{Kernel32, needs};
use sake::win::word::Word;
use sake::win::kernel32::file::{issue, writing};
use sake::win::kernel32::ports::Binding;
use sake_kernel32_core::status::Status;
use sake::win::kernel32::overlapped::{AsyncFile, Overlap, Quiet, finish, low_len, set};

/// 関数の表。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "SetFileCompletionNotificationModes", set_file_completion_notification_modes),
];

/// 済んでいない読み書きの OVERLAPPED の Internal (STATUS_PENDING)。
pub(super) const STATUS_PENDING: u32 = 0x103;

/// 位置の代わりに渡す、ファイルの今の位置を使う印 (FILE_USE_FILE_POINTER_POSITION)。
const CURRENT_POSITION: u64 = 0xFFFF_FFFF_FFFF_FFFE;

/// 位置の代わりに渡す、ファイルの終わりへ書く印 (FILE_WRITE_TO_END_OF_FILE)。
const END_OF_FILE: u64 = 0xFFFF_FFFF_FFFF_FFFF;

/// FILE_SKIP_COMPLETION_PORT_ON_SUCCESS。
const SKIP_PORT: u32 = 1;

/// FILE_SKIP_SET_EVENT_ON_HANDLE。
const SKIP_HANDLE: u32 = 2;

/// 渡された位置 `offset` の読み書きの始まり。`position` は今の位置、`length` はファイルの長さ。
///
/// # 契約
/// - 拒む: 最上位のビットの立つ位置は、書き込みの END_OF_FILE と FILE_FLAG_OVERLAPPED でないファイルの CURRENT_POSITION の他は `None` @kani(overlapped_offsets) @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 後: END_OF_FILE は `length`、CURRENT_POSITION は `position`、他は `offset` のまま @kani(overlapped_offsets)
///
/// 篩型で絞らない: 位置はゲストの値で、u64 の全ての値をとる
pub(super) const fn start_of(offset: u64, reading: bool, asynchronous: bool, position: u64, length: u64) -> Option<u64> {
    match offset {
        END_OF_FILE if !reading => Some(length),
        CURRENT_POSITION if !asynchronous => Some(position),
        0..=0x7FFF_FFFF_FFFF_FFFF => Some(offset),
        _ => None,
    }
}

/// `at` から `len` バイトの終わりが、ファイルの位置に収まるか。
///
/// # 契約
/// - 後: 終わりが符号つきの 64 ビットに収まるか @kani(overlapped_ranges_fit)
///
/// 篩型で絞らない: 収まりは符号つきと符号なしの混ざった和の性質で、Kani で確かめる
fn fits(at: u64, len: u32) -> bool {
    match at.checked_add(u64::from(len)) {
        Some(end) => end <= i64::MAX.cast_unsigned(),
        None => false,
    }
}

/// FILE_FLAG_OVERLAPPED で開いたファイル `key` の、立った合図を作って覚える。
///
/// # 契約
/// - 拒む: 合図を作れなければ `Limit`
/// - 後: `key` は [`AsyncFile`] で、合図は立ち、完了ポートに結ばれていない @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作れずに止まる
pub(super) fn opened(ctx: &mut Ctx<'_, '_, Kernel32>, key: FileKey) -> Result<(), End> {
    let process = ctx.process();
    let made = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1).starting_at(1)))?;
    let signal = made.map_err(End::Limit)?;
    needs::async_files_mut(ctx).insert(key, AsyncFile { signal, port: None, quiet: Quiet::default() });
    Ok(())
}

/// ファイルを完了ポートに結べなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unbound {
    /// FILE_FLAG_OVERLAPPED のファイルでない。
    Synchronous,
    /// もう結んである。
    Bound,
}

/// ファイル `key` を結べるか。
///
/// # 契約
/// - 拒む: FILE_FLAG_OVERLAPPED で開いていなければ `Synchronous`、もう (閉じたポートにでも) 結んであれば `Bound`
/// - 後: 他は結べる @test(sake::guests iocp::the_default_host_matches_windows)
pub(super) fn bindable(ctx: &Ctx<'_, '_, Kernel32>, key: FileKey) -> Result<(), Unbound> {
    match needs::async_files(ctx).get(&key) {
        None => Err(Unbound::Synchronous),
        Some(AsyncFile { port: Some(_), .. }) => Err(Unbound::Bound),
        Some(AsyncFile { port: None, .. }) => Ok(()),
    }
}

/// [`bindable`] なファイル `key` を `binding` のポートに結ぶ。
///
/// # 契約
/// - 後: 開いた [`AsyncFile`] なら、これから始める転送は `binding` へ知らせる @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn bind(ctx: &mut Ctx<'_, '_, Kernel32>, key: FileKey, binding: Binding) {
    if let Some(file) = needs::async_files_mut(ctx).get_mut(&key) {
        file.port = Some(binding);
    }
}

/// 渡されたイベントのハンドル `handle` の指すもの。
///
/// # 契約
/// - 拒む: イベントでないハンドルは ERROR_INVALID_HANDLE
/// - 後: 0 は `None`、イベントならその合図 @test(sake::guests asyncio::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはゲストの値で、u32 の全ての値をとる
pub(super) fn event_of(ctx: &Ctx<'_, '_, Kernel32>, handle: u32) -> Result<Option<ObjectId>, WinError> {
    if handle == 0 {
        return Ok(None);
    }
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Event(event)) => Ok(Some(event.object)),
        Some(_) | None => Err(WinError::INVALID_HANDLE),
    }
}

/// 読み書きの対象 `handle` のファイル。
///
/// # 契約
/// - 拒む: [`file_of`] の拒むもの、FILE_FLAG_OVERLAPPED でないファイルへの同時の読み書きなら `End`
/// - 後: ファイルでないものと無いハンドルは ERROR_INVALID_HANDLE、許されない向きは ERROR_ACCESS_DENIED の `Err`、他はそのファイル @test(sake::guests asyncio::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはゲストの値で、u32 の全ての値をとる
fn target(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, reading: bool) -> Result<Result<FileKey, WinError>, End> {
    let Some(key) = file_of(ctx, api, handle)? else { return Ok(Err(WinError::INVALID_HANDLE)) };
    let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
    if !(if reading { open.readable() } else { open.writable() }) {
        return Ok(Err(WinError::ACCESS_DENIED));
    }
    if open.busy() && !needs::async_files(ctx).contains_key(&key) {
        return Err(unsupported(api, Kernel32Case::ConcurrentSyncReadWrite));
    }
    Ok(Ok(key))
}

/// OVERLAPPED を渡した ReadFile (`access` が書き込み) と WriteFile (読み出し)。
///
/// # 契約
/// - 拒む: [`target`] と [`finish`] の拒むもの、FILE_FLAG_OVERLAPPED のファイルの [`fits`] でない範囲。ファイルの状態が無ければ内部の不変条件の違反
/// - 後: 転送量を 0、OVERLAPPED の Internal を STATUS_PENDING にしてから確かめる。[`target`] の失敗、触れない受け取り先は ERROR_NOACCESS、イベントでないハンドルは ERROR_INVALID_HANDLE、[`start_of`] の拒む位置と [`fits`] でない書き込みは ERROR_INVALID_PARAMETER、錠とぶつかる書き込みは ERROR_LOCK_VIOLATION、読めない中身は ERROR_INVALID_USER_BUFFER で FALSE (どれも済んだことを知らせない)。[`fits`] でない読み込みと、錠とぶつかる読み込みと長さ 0 はすぐ済み、他は記憶域の転送を出して待たせ、[`finish`] の答えを返す @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を出す途中で止まる
/// - 順序: 受け取り先を確かめてからイベントを下ろし、位置を確かめてからファイルの合図を下ろし、錠を見てから書く中身を読む
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, [u32; 5], Access) -> Result<Reply, End>)]
pub(super) fn transfer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, [handle, buffer, len, count, overlapped]: [u32; 5], access: Access) -> Result<Reply, End> {
    let reading = access == Access::Write;
    let (buffer, count, overlapped) = (Va::new(buffer), Va::new(count), Va::new(overlapped));
    if count.get() != 0
        && let Err(reply) = ctx.write_or_raise(count, &0u32.to_le_bytes())?
    {
        return Ok(reply);
    }
    let width = needs::word(ctx);
    if let Err(reply) = ctx.write_or_raise(overlapped, &pending(width))? {
        return Ok(reply);
    }
    let [low, high, signal] = match ctx.read_or_raise::<[u32; 3]>(offset_of(width, overlapped))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let file = match target(ctx, api, handle, reading)? {
        Ok(file) => file,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if reading && let Err(fault) = abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), access).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE);
    }
    let event = match event_of(ctx, signal) {
        Ok(event) => event,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if let Some(event) = event {
        set(ctx, event, false)?;
    }
    let position = ctx.core().files.get(file).ok_or(state("ハンドルの指すファイルが無い"))?.position();
    let length = ctx.core().files.length(file).ok_or(state("開いたファイルの長さが無い"))?;
    let known = needs::async_files(ctx).get(&file).copied();
    let Some(start) = start_of(u64::from(low) | u64::from(high) << 32, reading, known.is_some(), position, length) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    if let Some(known) = known {
        set(ctx, known.signal, false)?;
    }
    let port = known.and_then(|known| known.port).filter(|_| signal & 1 == 0);
    let overlap = Overlap { overlapped, count, file, event, port, asynchronous: known.is_some(), reading, start, buffer, len, settled: None };
    if !fits(start, len) {
        if known.is_some() {
            return Err(unsupported(api, Kernel32Case::AsyncRangeOverflow));
        }
        // 読み込みはファイルに届いてから断られるので、結果が残る (guest/overlapedge.golden の read.highest)。
        return if reading { finish(ctx, &overlap, Status::InvalidParameter, 0) } else { ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    }
    if len > 0 && ctx.core().files.barred(file, Span::within(sake_geom::Span { start, len: u64::from(len) }), if reading { Usage::Read } else { Usage::Write }) {
        if known.is_none() {
            // 錠に拒まれた読み書きは、位置だけを始まりへ動かす (guest/asyncio.golden の sync の read.locked と guest/overlapedge.golden の
            // write.locked)。
            ctx.parts().1.files.seek(file, start);
        }
        if !reading {
            return ctx.fail(WinError::LOCK_VIOLATION, FALSE);
        }
        return finish(ctx, &overlap, Status::Locked, 0);
    }
    let data = match abi::read_vec(ctx.process(), ctx.env(), buffer, if reading { 0 } else { host_len(len) }).or_fault()? {
        Ok(data) => data,
        Err(fault) => return ctx.fail(WinError::of_buffer(fault, Side::In), FALSE),
    };
    if len == 0 {
        return finish(ctx, &overlap, Status::Success, 0);
    }
    begin(ctx, overlap, data)
}

/// 確かめた転送 `overlap` を記憶域へ出し、呼んだスレッドを待たせる。`data` は書く中身。
///
/// # 契約
/// - 拒む: ファイルの状態が無いか、kome の失敗なら `End`
/// - 後: 要求を作れなければ ERROR_NO_SYSTEM_RESOURCES で FALSE。他は要求を出し、イベントを済むまで保持し、[`Overlap`] を要求から引けるように覚えて待たせる @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を出した後で止まる
///
/// 篩型で絞らない: 書く中身の長さは [`transfer`] が求めた長さで作る
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Overlap, Vec<u8>) -> Result<Reply, End>)]
fn begin(ctx: &mut Ctx<'_, '_, Kernel32>, overlap: Overlap, data: Vec<u8>) -> Result<Reply, End> {
    let Overlap { file, start, len, .. } = overlap;
    let token = ctx.core().files.get(file).ok_or(state("ハンドルの指すファイルが無い"))?.token();
    let transfer = if overlap.reading {
        Transfer::Read { file: token, offset: start, len }
    } else {
        writing(ctx, (file, token), start, data)?
    };
    let process = ctx.process();
    let Some(io) = issue(ctx, Outgoing::Storage(transfer), Some(file))? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE) };
    if let Some(event) = overlap.event {
        ctx.env().kernel.retain_object(process, event)?;
    }
    ctx.dll_mut().overlaps.insert(io, overlap);
    Ok(Reply::Block(Pending::Overlapped { io }))
}

/// STATUS_PENDING の Internal のバイト列。
///
/// # 契約
/// - 後: 語の幅の STATUS_PENDING @test(sake::guests x64overlap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 二つの値のどちらか
pub(super) fn pending(word: Word) -> Vec<u8> {
    u64::from(STATUS_PENDING).to_le_bytes().into_iter().take(low_len(word)).collect()
}

/// OVERLAPPED の中の位置 (Offset) の欄の番地。Internal と InternalHigh の二語の後ろで、その 8 バイト後が hEvent。
///
/// # 契約
/// - 後: `base` の二語の後ろ @test(sake::guests x64overlap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はゲストが決める
pub(super) const fn offset_of(word: Word, base: Va) -> Va {
    base.wrapping_add(word.size()).wrapping_add(word.size())
}

/// 呼び出しの対象 `handle` のファイル (向きは問わない)。
///
/// # 契約
/// - 拒む: コンソールと、他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション・ソケット) は Windows で測っていないので `End`
/// - 後: ファイルならその鍵、他と無いハンドルは `None` @test(sake::guests asyncio::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはゲストの値で、u32 の全ての値をとる
pub(super) fn file_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Option<FileKey>, End> {
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::File(key)) => Ok(Some(key)),
        Some(Object::ConsoleOutput(_)) => Err(unsupported(api, Kernel32Case::OverlappedConsole)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Socket(_)) => Err(unsupported(api, Kernel32Case::SocketHandle)),
        Some(_) | None => Ok(None),
    }
}

/// 知らせを消す旗 `flags` を [`Quiet`] に足す。
///
/// # 契約
/// - 拒む: 知らないビットがあるか、FILE_FLAG_OVERLAPPED でないファイル (`before` が `None`) に 0 でない旗なら `None` @kani(overlapped_notification_modes)
/// - 後: 前に消したものは残し、旗の消すものを足す @kani(overlapped_notification_modes) @test(sake::guests asyncio::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
pub(super) const fn quieter(before: Option<Quiet>, flags: u32) -> Option<Quiet> {
    if flags & !(SKIP_PORT | SKIP_HANDLE) != 0 {
        return None;
    }
    match before {
        Some(before) => Some(Quiet { port: before.port || flags & SKIP_PORT != 0, handle: before.handle || flags & SKIP_HANDLE != 0 }),
        None if flags == 0 => Some(Quiet { port: false, handle: false }),
        None => None,
    }
}

/// `SetFileCompletionNotificationModes(ファイル, 旗)`。旗は 8 ビット。
///
/// # 契約
/// - 拒む: [`file_of`] の拒むもの
/// - 後: ファイルでなければ ERROR_INVALID_HANDLE、[`quieter`] の拒む旗は ERROR_INVALID_PARAMETER で FALSE。他は知らせを消して最後のエラーを変えずに TRUE @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Flags)) -> Result<Reply, End>)]
fn set_file_completion_notification_modes(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, flags): (Handle, Flags)) -> Result<Reply, End> {
    if let Some(Object::Pipe(end)) = ctx.core().handles.get(handle) {
        return crate::pipe::later::quieten(ctx, end, flags.0 & 0xFF);
    }
    let Some(key) = file_of(ctx, "SetFileCompletionNotificationModes", handle.0)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    let known = needs::async_files(ctx).get(&key).map(|file| file.quiet);
    let Some(quiet) = quieter(known, flags.0 & 0xFF) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if let Some(file) = needs::async_files_mut(ctx).get_mut(&key) {
        file.quiet = quiet;
    }
    Ok(Reply::Return(TRUE))
}
