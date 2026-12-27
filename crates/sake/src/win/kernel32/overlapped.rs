//! 位置を渡す読み書き (ReadFile・WriteFile の OVERLAPPED) と、FILE_FLAG_OVERLAPPED で開いたファイル、
//! `SetFileCompletionNotificationModes`。
//!
//! Windows 実機 (guest/asyncio.golden) では、中身が記憶にあるファイルの転送は呼び出しが戻る時に済んでいて、FILE_FLAG_OVERLAPPED の
//! ファイルの読み込みだけが ERROR_IO_PENDING で答える。ここでも記憶域の転送が済むまで呼んだスレッドを待たせ、済んだ結果
//! (OVERLAPPED の欄・イベント・ファイルの合図・完了ポートの通知) を書いてから、実機と同じ答えで戻す。

use sake_save::Save;
use kome::{IoId, IoOutcome, ObjectId};

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::host::{StorageError, UNREAD};
use crate::svc::files::FileKey;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::word::Word;
use crate::win::kernel32::ports::Binding;
use crate::win::state;

pub use sake_kernel32_core::status::Status;

/// 済んだ読み書きの結果の、最後のエラー。
#[must_use]
pub const fn last_error(status: Status) -> Option<WinError> {
    match status {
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

/// SetFileCompletionNotificationModes で消した知らせ (一度消すと戻らない)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Quiet {
    /// すぐに成功した転送を完了ポートへ知らせない。
    #[save(1)]
    pub port: bool,
    /// ファイルの合図を立てない。
    #[save(2)]
    pub handle: bool,
}

/// FILE_FLAG_OVERLAPPED で開いたファイル。
#[derive(Clone, Copy, Debug, Save)]
pub struct AsyncFile {
    /// ファイルのハンドルを待つ合図 (開いた時は立っている)。
    #[save(1)]
    pub signal: ObjectId,
    /// 結んだ完了ポート。
    #[save(2)]
    pub port: Option<Binding>,
    /// 終わりを知らせない所。
    #[save(3)]
    pub quiet: Quiet,
}

/// 進んでいる一つの読み書き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Overlap {
    /// OVERLAPPED の番地。
    #[save(1)]
    pub overlapped: Va,
    /// 転送量を書く場所 (0 なら書かない)。
    #[save(2)]
    pub count: Va,
    /// 読み書きするファイル。
    #[save(3)]
    pub file: FileKey,
    /// 済んだら立てるイベント。
    #[save(4)]
    pub event: Option<ObjectId>,
    /// 済んだら知らせる完了ポート (イベントの下位のビットが立っていれば知らせない)。
    #[save(5)]
    pub port: Option<Binding>,
    /// FILE_FLAG_OVERLAPPED のファイルか。
    #[save(6)]
    pub asynchronous: bool,
    /// 読むか (偽なら書く)。
    #[save(7)]
    pub reading: bool,
    /// ファイルの中の始まり。
    #[save(8)]
    pub start: u64,
    /// 読み込む先 (書き込みでは使わない)。
    #[save(9)]
    pub buffer: Va,
    /// 求めた長さ。
    #[save(10)]
    pub len: u32,
    /// 記憶域の転送の結果と、転送したバイト数。
    #[save(11)]
    pub settled: Option<(Status, u32)>,
}

/// 記憶域の要求の終端 `outcome` の、転送したバイト数と失敗。
///
/// # 契約
/// - 拒む: 記憶域の、アクセスの拒否の他の失敗は `Host`。知らない失敗の番号か、32 ビットに収まらない転送量なら内部の不変条件の違反
/// - 後: 転送したバイト数と、取り消したなら `Cancelled`、拒まれたなら `Denied`、成功なら `Success` @test(short_transfers_are_continued_until_the_request_is_whole)
pub(in crate::win) fn ended(outcome: IoOutcome) -> Result<(u32, Status), End> {
    let (transferred, status) = match outcome {
        IoOutcome::Done { transferred } => (transferred, Status::Success),
        IoOutcome::Cancelled { transferred } => (transferred, Status::Cancelled),
        IoOutcome::Failed { error: UNREAD, transferred } => (transferred, Status::PipeClosing),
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

/// 記憶域の転送が終端した。読んだ中身をゲストへ書き、ファイルの位置と長さを進めて、結果を覚える。
///
/// # 契約
/// - 拒む: [`ended`] の拒むもの、写像の残るファイルへの書き込みの失敗、覚えていない要求、または転送量より短い中身なら `End`
/// - 後: 読んだ中身を受け取り先へ書き (書けなければ `BadBuffer` で 0 バイト)、求めた長さが残って 1 バイトも読めなければ `EndOfFile`。ファイルの要求を一つ終える (FILE_FLAG_OVERLAPPED のファイルの位置は動かさない) @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 中身を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, IoId, IoOutcome, &[u8]) -> Result<(), End>)]
pub fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, io: IoId, outcome: IoOutcome, data: &[u8]) -> Result<(), End> {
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
    core.files.end_at(overlap.file, sake_geom::Span { start: overlap.start, len: u64::from(done) }, wrote, !overlap.asynchronous, env.host);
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

/// 転送の結果として OVERLAPPED か IO_STATUS_BLOCK に書くもの。
#[derive(Clone, Copy, Debug)]
pub struct Outcome {
    /// NTSTATUS。
    pub status: u32,
    /// 運んだバイト数。
    pub count: u32,
}

/// Internal と InternalHigh のバイト列。どちらも番地の幅 `word` の語 (x64 の OVERLAPPED は 8 バイトずつ)。
///
/// # 契約
/// - 後: 先の語が `status`、次の語が `count` @test(sake::guests asyncio::the_default_host_matches_windows) @test(sake::guests x64overlap::the_default_host_matches_windows)
#[must_use]
pub fn words(word: Word, Outcome { status, count }: Outcome) -> Vec<u8> {
    [status, count].into_iter().flat_map(|value| u64::from(value).to_le_bytes().into_iter().take(low_len(word))).collect()
}

/// 番地の幅の語のバイト数。
///
/// # 契約
/// - 後: 4 か 8 @test(sake::guests x64overlap::the_default_host_matches_windows)
#[must_use]
pub const fn low_len(word: Word) -> usize {
    match word {
        Word::Narrow => 4,
        Word::Wide => 8,
    }
}

/// 転送を待ったままスレッドが終わった (要求は kome が取り消しを求める)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 要求の覚えを消し、終端していなければファイルの要求を一つ終え、プロセスが生きていれば保持したイベントを放す @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 失敗: 変えうる win, env — 覚えを消した後で放せずに止まる
pub(in crate::win) fn abandon(win: &mut crate::win::Windows, env: &mut crate::win::Env<'_>, io: IoId, alive: bool) -> Result<(), End> {
    win.core.transfers.remove(&io);
    let Some(overlap) = win.own.kernel32.overlaps.remove(&io) else { return Ok(()) };
    if overlap.settled.is_none() {
        win.core.files.end_at(overlap.file, sake_geom::Span { start: overlap.start, len: 0 }, None, false, env.host);
    }
    if let Some(event) = overlap.event
        && alive
    {
        env.kernel.release_object(win.core.process, event)?;
    }
    Ok(())
}

