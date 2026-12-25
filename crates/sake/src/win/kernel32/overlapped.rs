//! 位置を渡す読み書き (ReadFile・WriteFile の OVERLAPPED) と、FILE_FLAG_OVERLAPPED で開いたファイル、
//! `SetFileCompletionNotificationModes`。
//!
//! Windows 実機 (guest/asyncio.golden) では、中身が記憶にあるファイルの転送は呼び出しが戻る時に済んでいて、FILE_FLAG_OVERLAPPED の
//! ファイルの読み込みだけが ERROR_IO_PENDING で答える。ここでも記憶域の転送が済むまで呼んだスレッドを待たせ、済んだ結果
//! (OVERLAPPED の欄・イベント・ファイルの合図・完了ポートの通知) を書いてから、実機と同じ答えで戻す。

use sake_save::Save;
use crate::win::args::Flags;
use kome::{IoId, IoOutcome, ObjectId, SignalMode, SignalOp, SignalSpec};
use sake_cpu::exec::Access;

use crate::end::{End, or_limit};
use crate::guest::{Va, host_len};
use crate::host::{StorageError, Transfer};
use crate::svc::files::{FileKey, OpenFile, Span, Usage};
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::{Side, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::pipe::later;
use crate::win::kernel32::needs;
use crate::win::word::Word;
use crate::win::kernel32::file::{issue, writing};
use crate::win::kernel32::ports::{self, Binding, Packet};
use crate::win::{Outgoing, Pending, Reply, state};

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

/// 済んだ読み書きの結果 (OVERLAPPED の Internal に書く番号と、関数の最後のエラー)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) enum Status {
    /// 済んだ。
    #[save(1)]
    Success,
    /// ファイルの終わりからの読み込み。
    #[save(2)]
    EndOfFile,
    /// 他のハンドルの錠とぶつかる範囲の読み込み。
    #[save(3)]
    Locked,
    /// 記憶域が拒んだ。
    #[save(4)]
    Denied,
    /// 取り消した。
    #[save(5)]
    Cancelled,
    /// 読んでいる間に受け取り先へ書けなくなった。
    #[save(6)]
    BadBuffer,
    /// 終わりが符号つきの 64 ビットに収まらない読み出し。
    #[save(7)]
    InvalidParameter,
    /// 掛けられない錠。
    #[save(8)]
    LockNotGranted,
    /// 外す錠が無い。
    #[save(9)]
    RangeNotLocked,
    /// 待つ間に相手の端が閉じた。
    #[save(10)]
    PipeBroken,
    /// 64 ビットをあふれる錠の範囲。
    #[save(11)]
    InvalidLockRange,
    /// その端ではできない頼み。
    #[save(12)]
    InvalidRequest,
    /// サーバーが切ったパイプ。
    #[save(13)]
    PipeDisconnected,
    /// もうつながっているパイプ。
    #[save(14)]
    PipeConnected,
    /// 相手の端が閉じたパイプ。
    #[save(15)]
    PipeClosing,
    /// 相手を待っているパイプ。
    #[save(16)]
    PipeListening,
    /// 読むものの無い、待たない端。
    #[save(17)]
    PipeEmpty,
    /// 済んでいない読み書きのあるパイプ。
    #[save(18)]
    PipeBusy,
    /// 頼みに合わない段階か読み方のパイプ。
    #[save(19)]
    InvalidPipeState,
    /// 読み残しのあるメッセージ。
    #[save(20)]
    MoreData,
}

impl Status {
    /// NTSTATUS の番号。
    ///
    /// # 契約
    /// - 後: STATUS_SUCCESS・STATUS_END_OF_FILE・STATUS_FILE_LOCK_CONFLICT・STATUS_ACCESS_DENIED・STATUS_CANCELLED・STATUS_ACCESS_VIOLATION・STATUS_INVALID_PARAMETER・STATUS_LOCK_NOT_GRANTED・STATUS_RANGE_NOT_LOCKED・STATUS_PIPE_BROKEN・STATUS_INVALID_LOCK_RANGE・STATUS_INVALID_DEVICE_REQUEST・STATUS_PIPE_DISCONNECTED・STATUS_PIPE_CONNECTED・STATUS_PIPE_CLOSING・STATUS_PIPE_LISTENING・STATUS_PIPE_EMPTY・STATUS_PIPE_BUSY・STATUS_INVALID_PIPE_STATE・STATUS_BUFFER_OVERFLOW @kani(overlapped_statuses) @test(sake::guests asyncio::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号は変種ごとの定数で、範囲に意味が無い
    pub(in crate::win) const fn code(self) -> u32 {
        match self {
            Status::Success => 0,
            Status::EndOfFile => 0xC000_0011,
            Status::Locked => 0xC000_0054,
            Status::Denied => 0xC000_0022,
            Status::Cancelled => 0xC000_0120,
            Status::BadBuffer => 0xC000_0005,
            Status::InvalidParameter => 0xC000_000D,
            Status::LockNotGranted => 0xC000_0055,
            Status::RangeNotLocked => 0xC000_007E,
            Status::PipeBroken => 0xC000_014B,
            Status::InvalidLockRange => 0xC000_01A1,
            Status::InvalidRequest => 0xC000_0010,
            Status::PipeDisconnected => 0xC000_00B0,
            Status::PipeConnected => 0xC000_00B2,
            Status::PipeClosing => 0xC000_00B1,
            Status::PipeListening => 0xC000_00B3,
            Status::PipeEmpty => 0xC000_00D9,
            Status::PipeBusy => 0xC000_00AE,
            Status::InvalidPipeState => 0xC000_00AD,
            Status::MoreData => 0x8000_0005,
        }
    }

    /// 失敗の最後のエラー。
    ///
    /// # 契約
    /// - 拒む: 済んだなら `None`
    /// - 後: ERROR_HANDLE_EOF・ERROR_LOCK_VIOLATION・ERROR_ACCESS_DENIED・ERROR_OPERATION_ABORTED・ERROR_NOACCESS・ERROR_INVALID_PARAMETER・ERROR_NOT_LOCKED・ERROR_BROKEN_PIPE・ERROR_INVALID_LOCK_RANGE・ERROR_INVALID_FUNCTION・ERROR_PIPE_NOT_CONNECTED・ERROR_PIPE_CONNECTED・ERROR_NO_DATA・ERROR_PIPE_LISTENING・ERROR_PIPE_BUSY・ERROR_BAD_PIPE・ERROR_MORE_DATA (掛けられない錠も ERROR_LOCK_VIOLATION) @kani(overlapped_statuses) @test(sake::guests asyncio::the_default_host_matches_windows)
    pub(in crate::win) const fn error(self) -> Option<WinError> {
        match self {
            Status::Success => None,
            Status::EndOfFile => Some(WinError::HANDLE_EOF),
            Status::Locked | Status::LockNotGranted => Some(WinError::LOCK_VIOLATION),
            Status::Denied => Some(WinError::ACCESS_DENIED),
            Status::Cancelled => Some(WinError::OPERATION_ABORTED),
            Status::BadBuffer => Some(WinError::BUFFER_LOST),
            Status::InvalidParameter => Some(WinError::INVALID_PARAMETER),
            Status::RangeNotLocked => Some(WinError::NOT_LOCKED),
            Status::PipeBroken => Some(super::pipe::BROKEN_PIPE),
            Status::InvalidLockRange => Some(WinError::INVALID_LOCK_RANGE),
            Status::InvalidRequest => Some(WinError::INVALID_FUNCTION),
            Status::PipeDisconnected => Some(super::pipe::PIPE_NOT_CONNECTED),
            Status::PipeConnected => Some(super::pipe::PIPE_CONNECTED),
            Status::PipeClosing | Status::PipeEmpty => Some(super::pipe::NO_DATA),
            Status::PipeListening => Some(super::pipe::PIPE_LISTENING),
            Status::PipeBusy => Some(super::pipe::PIPE_BUSY),
            Status::InvalidPipeState => Some(super::pipe::BAD_PIPE),
            Status::MoreData => Some(super::pipe::MORE_DATA),
        }
    }
}

/// SetFileCompletionNotificationModes で消した知らせ (一度消すと戻らない)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Quiet {
    /// すぐに成功した転送を完了ポートへ知らせない。
    #[save(1)]
    pub(super) port: bool,
    /// ファイルの合図を立てない。
    #[save(2)]
    pub(super) handle: bool,
}

/// FILE_FLAG_OVERLAPPED で開いたファイル。
#[derive(Clone, Copy, Debug, Save)]
pub(in crate::win) struct AsyncFile {
    /// ファイルのハンドルを待つ合図 (開いた時は立っている)。
    #[save(1)]
    pub(in crate::win) signal: ObjectId,
    /// 結んだ完了ポート。
    #[save(2)]
    port: Option<Binding>,
    #[save(3)]
    quiet: Quiet,
}

/// 進んでいる一つの読み書き。
#[derive(Clone, Copy, Debug, Save)]
pub(in crate::win) struct Overlap {
    /// OVERLAPPED の番地。
    #[save(1)]
    overlapped: Va,
    /// 転送量を書く場所 (0 なら書かない)。
    #[save(2)]
    count: Va,
    #[save(3)]
    file: FileKey,
    /// 済んだら立てるイベント。
    #[save(4)]
    event: Option<ObjectId>,
    /// 済んだら知らせる完了ポート (イベントの下位のビットが立っていれば知らせない)。
    #[save(5)]
    port: Option<Binding>,
    /// FILE_FLAG_OVERLAPPED のファイルか。
    #[save(6)]
    asynchronous: bool,
    #[save(7)]
    reading: bool,
    /// ファイルの中の始まり。
    #[save(8)]
    start: u64,
    /// 読み込む先 (書き込みでは使わない)。
    #[save(9)]
    buffer: Va,
    /// 求めた長さ。
    #[save(10)]
    len: u32,
    /// 記憶域の転送の結果と、転送したバイト数。
    #[save(11)]
    settled: Option<(Status, u32)>,
}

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

/// 済んだ転送の、関数の答え: 成功か (TRUE) と、失敗の最後のエラー。
///
/// # 契約
/// - 拒む: 成功なら `None`
/// - 後: FILE_FLAG_OVERLAPPED のファイルの読み込みは結果によらず ERROR_IO_PENDING、他は結果の [`Status::error`] @kani(overlapped_answers) @test(sake::guests asyncio::the_default_host_matches_windows)
const fn answer(asynchronous: bool, reading: bool, status: Status) -> Option<WinError> {
    if asynchronous && reading { Some(WinError::IO_PENDING) } else { status.error() }
}

/// 結んだファイルの済んだ転送を完了ポートへ知らせるか。
///
/// # 契約
/// - 後: FILE_SKIP_COMPLETION_PORT_ON_SUCCESS のファイルは、すぐに成功した (ERROR_IO_PENDING で答えない) 転送を知らせない。他は知らせる @kani(overlapped_answers) @test(sake::guests iocp::the_default_host_matches_windows)
const fn reports(quiet: bool, answered: Option<WinError>) -> bool {
    !(quiet && answered.is_none())
}

/// 記憶域の要求の終端 `outcome` の、転送したバイト数と失敗。
///
/// # 契約
/// - 拒む: 記憶域の、アクセスの拒否の他の失敗は `Host`。知らない失敗の番号か、32 ビットに収まらない転送量なら内部の不変条件の違反
/// - 後: 転送したバイト数と、取り消したなら `Cancelled`、拒まれたなら `Denied`、成功なら `Success` @test(short_transfers_are_continued_until_the_request_is_whole)
///
/// 篩型で絞らない: 転送量はどの値でも (32 ビットに収まるかを見るだけ)
pub(in crate::win) fn ended(outcome: IoOutcome) -> Result<(u32, Status), End> {
    let (transferred, status) = match outcome {
        IoOutcome::Done { transferred } => (transferred, Status::Success),
        IoOutcome::Cancelled { transferred } => (transferred, Status::Cancelled),
        IoOutcome::Failed { error: code, transferred } => match StorageError::from_code(code) {
            Some(StorageError::AccessDenied) => (transferred, Status::Denied),
            Some(
                other @ (StorageError::NotFound
                | StorageError::PathNotFound
                | StorageError::IsDirectory
                | StorageError::AlreadyExists
                | StorageError::NotEmpty
                | StorageError::NotDirectory
                | StorageError::Failed),
            ) => return Err(End::Host(other)),
            None => return Err(state("記憶域が出していない失敗の番号")),
        },
    };
    Ok((u32::try_from(transferred).map_err(|_| state("32 ビットに収まらない転送量"))?, status))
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
    ctx.parts().1.asyncs.insert(key, AsyncFile { signal, port: None, quiet: Quiet::default() });
    Ok(())
}

/// ゲストがファイル `key` のハンドルを一つ閉じた。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 写したハンドルが残れば何もしない。[`AsyncFile`] なら忘れて合図を放す。進んでいる転送は、結んだポートへ済んだことを知らせる @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 忘れた後で放せずに止まる
pub(super) fn closed(ctx: &mut Ctx<'_, '_, Kernel32>, key: FileKey) -> Result<(), End> {
    if ctx.core().files.get(key).is_some_and(OpenFile::held) {
        return Ok(());
    }
    let process = ctx.process();
    if let Some(file) = ctx.parts().1.asyncs.remove(&key) {
        ctx.env().kernel.release_object(process, file.signal)?;
    }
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
    match ctx.core().asyncs.get(&key) {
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
    if let Some(file) = ctx.parts().1.asyncs.get_mut(&key) {
        file.port = Some(binding);
    }
}

/// 合図 `signal` を立てる (`up`) か下ろす。
fn set(ctx: &mut Ctx<'_, '_, Kernel32>, signal: ObjectId, up: bool) -> Result<(), End> {
    let process = ctx.process();
    ctx.env().kernel.signal(process, signal, SignalOp::Set(u64::from(up)))?;
    Ok(())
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
    if open.busy() && !ctx.core().asyncs.contains_key(&key) {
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
    let known = ctx.core().asyncs.get(&file).copied();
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
    if len > 0 && ctx.core().files.barred(file, Span::within(start, u64::from(len)), if reading { Usage::Read } else { Usage::Write }) {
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

/// 記憶域の転送が終端した。読んだ中身をゲストへ書き、ファイルの位置と長さを進めて、結果を覚える。
///
/// # 契約
/// - 拒む: [`ended`] の拒むもの、写像の残るファイルへの書き込みの失敗、覚えていない要求、または転送量より短い中身なら `End`
/// - 後: 読んだ中身を受け取り先へ書き (書けなければ `BadBuffer` で 0 バイト)、求めた長さが残って 1 バイトも読めなければ `EndOfFile`。ファイルの要求を一つ終える (FILE_FLAG_OVERLAPPED のファイルの位置は動かさない) @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 中身を書いた後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, IoId, IoOutcome, &[u8]) -> Result<(), End>)]
pub(in crate::win) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, io: IoId, outcome: IoOutcome, data: &[u8]) -> Result<(), End> {
    let overlap = *ctx.dll().overlaps.get(&io).ok_or(state("終端した位置を渡す読み書きの覚えが無い"))?;
    let (mut done, mut status) = ended(outcome)?;
    if status != Status::Success {
        done = 0;
        if !overlap.reading && lost_behind_view(ctx, overlap.file) {
            return Err(unsupported("WriteFile", Kernel32Case::MappedFileWriteFailed));
        }
    } else if overlap.reading {
        let bytes = data.get(..host_len(done)).ok_or(state("転送量より短い内容"))?;
        let process = ctx.process();
        if abi::write_bytes(process, ctx.env(), overlap.buffer, bytes).or_fault()?.is_err() {
            (done, status) = (0, Status::BadBuffer);
        } else if done == 0 {
            status = Status::EndOfFile;
        }
    }
    let (dll, core, env) = ctx.parts();
    let wrote = (!overlap.reading).then(|| core.file_time(env));
    core.files.end_at(overlap.file, overlap.start, u64::from(done), wrote, !overlap.asynchronous, env.host);
    dll.overlaps.insert(io, Overlap { settled: Some((status, done)), ..overlap });
    Ok(())
}

/// ファイル `key` を裏にする写像が残っているか (書き込みの失敗は、写像に先に書いた内容と食い違う)。
///
/// # 契約
/// - 後: 開いているファイルの道筋に写像があるか @test(sake::guests filemapro::the_default_host_matches_windows)
fn lost_behind_view(ctx: &Ctx<'_, '_, Kernel32>, key: FileKey) -> bool {
    ctx.core().files.get(key).is_some_and(|open| ctx.dll().mappings.largest_on(open.path()).is_some())
}

/// 転送の待ちが解けた。
///
/// # 契約
/// - 拒む: 覚えの無いか終端していない要求なら内部の不変条件の違反。[`finish`] の拒むもの
/// - 後: 要求と保持したイベントを放し、[`finish`] の答え @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を放した後で止まる
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, io: IoId) -> Result<Reply, End> {
    let overlap = ctx.dll_mut().overlaps.remove(&io).ok_or(state("待ちの解けた位置を渡す読み書きの覚えが無い"))?;
    let (status, done) = overlap.settled.ok_or(state("終端していない読み書きの待機が解けた"))?;
    ctx.env().kernel.release_io(io)?;
    ctx.parts().1.transfers.remove(&io);
    let reply = finish(ctx, &overlap, status, done)?;
    let process = ctx.process();
    if let Some(event) = overlap.event {
        ctx.env().kernel.release_object(process, event)?;
    }
    Ok(reply)
}

/// Internal と InternalHigh のバイト列。どちらも番地の幅 `word` の語 (x64 の OVERLAPPED は 8 バイトずつ)。
///
/// # 契約
/// - 後: 先の語が `status`、次の語が `count` @test(sake::guests asyncio::the_default_host_matches_windows) @test(sake::guests x64overlap::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットの組み立ては Flux で追えない (docs/flux.md)
pub(in crate::win) fn words(word: Word, status: u32, count: u32) -> Vec<u8> {
    [status, count].into_iter().flat_map(|value| u64::from(value).to_le_bytes().into_iter().take(low_len(word))).collect()
}

/// 番地の幅の語のバイト数。
///
/// # 契約
/// - 後: 4 か 8 @test(sake::guests x64overlap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 二つの値のどちらか
const fn low_len(word: Word) -> usize {
    match word {
        Word::Narrow => 4,
        Word::Wide => 8,
    }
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
    base.wrapping_add(word.len()).wrapping_add(word.len())
}

/// 済んだ転送をゲストへ見せて、関数の答えを決める。
///
/// # 契約
/// - 拒む: OVERLAPPED に触れられなくなっていれば `End`
/// - 後: OVERLAPPED に結果と転送量を書き、イベント (無ければファイルの合図、[`Quiet`] で消していなければ) を立て、[`reports`] なら結んだポートへ知らせる。答えは [`answer`]: 失敗なら FALSE、成功なら転送量を `count` へ書いて最後のエラーを変えずに TRUE @test(sake::guests asyncio::the_default_host_matches_windows) @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 結果を書いた後で止まる
/// - 順序: 結果を書いてから合図を立てる
///
/// 篩型で絞らない: 転送量はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &Overlap, Status, u32) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, Kernel32>, overlap: &Overlap, status: Status, done: u32) -> Result<Reply, End> {
    let process = ctx.process();
    let filled = words(needs::word(ctx), status.code(), done);
    if abi::write_bytes(process, ctx.env(), overlap.overlapped, &filled).or_fault()?.is_err() {
        let api = if overlap.reading { "ReadFile" } else { "WriteFile" };
        return Err(unsupported(api, Kernel32Case::OverlappedLost));
    }
    let known = ctx.core().asyncs.get(&overlap.file).copied();
    let quiet = known.map_or_else(Quiet::default, |known| known.quiet);
    if let Some(event) = overlap.event {
        set(ctx, event, true)?;
    } else if let Some(known) = known
        && !quiet.handle
    {
        set(ctx, known.signal, true)?;
    }
    let answered = answer(overlap.asynchronous, overlap.reading, status);
    if let Some(Binding { port, key }) = overlap.port
        && reports(quiet.port, answered)
    {
        ports::post(ctx, port, Packet { key, overlapped: overlap.overlapped.get(), status, count: done })?;
    }
    if let Some(error) = answered {
        return ctx.fail(error, FALSE);
    }
    if overlap.count.get() != 0
        && let Err(reply) = ctx.write_or_raise(overlap.count, &done.to_le_bytes())?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// 転送を待ったままスレッドが終わった (要求は kome が取り消しを求める)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 要求の覚えを消し、終端していなければファイルの要求を一つ終え、プロセスが生きていれば保持したイベントを放す @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 覚えを消した後で放せずに止まる
pub(in crate::win) fn abandon(win: &mut crate::win::Windows, env: &mut crate::win::Env<'_>, io: IoId, alive: bool) -> Result<(), End> {
    win.core.transfers.remove(&io);
    let Some(overlap) = win.own.kernel32.overlaps.remove(&io) else { return Ok(()) };
    if overlap.settled.is_none() {
        win.core.files.end_at(overlap.file, overlap.start, 0, None, false, env.host);
    }
    if let Some(event) = overlap.event
        && alive
    {
        env.kernel.release_object(win.core.process, event)?;
    }
    Ok(())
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
        return later::quieten(ctx, end, flags.0 & 0xFF);
    }
    let Some(key) = file_of(ctx, "SetFileCompletionNotificationModes", handle.0)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    let known = ctx.core().asyncs.get(&key).map(|file| file.quiet);
    let Some(quiet) = quieter(known, flags.0 & 0xFF) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if let Some(file) = ctx.parts().1.asyncs.get_mut(&key) {
        file.quiet = quiet;
    }
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
