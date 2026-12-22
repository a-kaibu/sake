//! 同期のハンドルへ渡された OVERLAPPED: 読み書きと錠の始まりの位置、結果の置き場、済んだ知らせのイベント。
//!
//! 呼ぶと Internal が STATUS_PENDING になり、要求がファイルか装置に届いて済めば (失敗でも)、Internal に NTSTATUS、InternalHigh に
//! 転送量が入り、イベントがシグナルになる。その前に断られた要求は STATUS_PENDING を残す
//! (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。

use kome::{ObjectId, SignalOp};

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::{STATUS_ACCESS_VIOLATION, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;

/// Internal に書く、済んだ要求の NTSTATUS。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Status {
    /// 成功。
    Success,
    /// 読んだ所はファイルの終わりか、その先。
    EndOfFile,
    /// 終わりが符号つきの 64 ビットに収まらない読み出し。
    InvalidParameter,
    /// 記憶域が許さない。
    AccessDenied,
    /// 錠とぶつかる読み出し。
    FileLockConflict,
    /// 掛けられない錠。
    LockNotGranted,
    /// 外す錠が無い。
    RangeNotLocked,
    /// 取り消された。
    Cancelled,
    /// 待つ間に相手の端が閉じた。
    PipeBroken,
    /// 64 ビットをあふれる錠の範囲。
    InvalidLockRange,
}

impl Status {
    /// NTSTATUS の番号。
    ///
    /// # 契約
    /// - 後: Windows の番号 @test(sake::guests overlap::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号は Windows の定数
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn code(self) -> u32 {
        match self {
            Self::Success => 0,
            Self::EndOfFile => 0xC000_0011,
            Self::InvalidParameter => 0xC000_000D,
            Self::AccessDenied => 0xC000_0022,
            Self::FileLockConflict => 0xC000_0054,
            Self::LockNotGranted => 0xC000_0055,
            Self::RangeNotLocked => 0xC000_007E,
            Self::Cancelled => 0xC000_0120,
            Self::PipeBroken => 0xC000_014B,
            Self::InvalidLockRange => 0xC000_01A1,
        }
    }

    /// ゲストへ返す最後のエラー (RtlNtStatusToDosError の対応)。
    ///
    /// # 契約
    /// - 拒む: 成功なら `None`
    /// - 後: 他は Windows の対応の値 @test(sake::guests overlap::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Option<WinError>)]
    pub(super) const fn error(self) -> Option<WinError> {
        match self {
            Self::Success => None,
            Self::EndOfFile => Some(HANDLE_EOF),
            Self::InvalidParameter => Some(WinError::INVALID_PARAMETER),
            Self::AccessDenied => Some(WinError::ACCESS_DENIED),
            Self::FileLockConflict | Self::LockNotGranted => Some(WinError::LOCK_VIOLATION),
            Self::RangeNotLocked => Some(WinError::NOT_LOCKED),
            Self::Cancelled => Some(WinError::OPERATION_ABORTED),
            Self::PipeBroken => Some(super::pipe::duct::BROKEN_PIPE),
            Self::InvalidLockRange => Some(WinError::INVALID_LOCK_RANGE),
        }
    }
}

/// まだ済んでいない要求の Internal。
const STATUS_PENDING: u32 = 0x103;

/// ファイルの終わりを読んだ (ERROR_HANDLE_EOF)。
pub(in crate::win) const HANDLE_EOF: WinError = WinError::code::<38>();

/// 読んだ OVERLAPPED。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Area {
    /// 置き場 (先頭は Internal と InternalHigh)。
    pub(super) base: Va,
    /// 位置の下と上の 32 ビット。
    pub(super) offset: [u32; 2],
    /// 済めばシグナルになるイベントのハンドル (0 は無し)。
    pub(super) event: u32,
}

/// 済んだ要求の結果を書く所と、シグナルにするイベント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    /// Internal と InternalHigh の置き場。
    pub base: Va,
    /// 済めばシグナルになるイベント。
    pub event: Option<ObjectId>,
}

/// OVERLAPPED を読む。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の返事
/// - 後: 位置とイベント @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れられない理由を覚える
///
/// 篩型で絞らない: 番地はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<Area, Reply>, End>)]
pub(super) fn area(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32) -> Result<Result<Area, Reply>, End> {
    let base = Va::new(at);
    let read = ctx.read_or_raise::<[u32; 5]>(base)?;
    Ok(read.map(|[_, _, low, high, event]| Area { base, offset: [low, high], event }))
}

/// OVERLAPPED を読み、Internal を STATUS_PENDING にする (InternalHigh は変えない)。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の返事
/// - 後: [`area`] の値。Internal は STATUS_PENDING @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れられない理由を覚える
///
/// 篩型で絞らない: 番地はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<Area, Reply>, End>)]
pub(super) fn begun(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32) -> Result<Result<Area, Reply>, End> {
    match area(ctx, at)? {
        Ok(area) => Ok(ctx.write_or_raise(area.base, &STATUS_PENDING.to_le_bytes())?.map(|()| area)),
        Err(reply) => Ok(Err(reply)),
    }
}

/// OVERLAPPED のイベントのハンドルが指すイベント。
///
/// # 契約
/// - 拒む: レジストリのキーのハンドルは止める
/// - 後: 0 なら `None`、イベントならその合図、他のハンドルは ERROR_INVALID_HANDLE @test(sake::guests overlapedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<Result<Option<ObjectId>, WinError>, End>)]
pub(super) fn event_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Result<Option<ObjectId>, WinError>, End> {
    if handle == 0 {
        return Ok(Ok(None));
    }
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Event(event)) => Ok(Ok(Some(event))),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Socket(_)) => Err(unsupported(api, Kernel32Case::SocketHandle)),
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_)) | None => Ok(Err(WinError::INVALID_HANDLE)),
    }
}

/// 要求を始める: イベントをシグナルでなくする。
///
/// # 契約
/// - 拒む: [`event_of`] の拒むもの、またはイベントに合図を送れなければ `End`
/// - 後: イベントが無いか正しければ、それをシグナルでなくして結果を書く所。イベントでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を送る途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Area) -> Result<Result<Notice, WinError>, End>)]
pub(super) fn opened(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, area: Area) -> Result<Result<Notice, WinError>, End> {
    let event = match event_of(ctx, api, area.event)? {
        Ok(event) => event,
        Err(error) => return Ok(Err(error)),
    };
    if let Some(event) = event {
        let process = ctx.process();
        ctx.env().kernel.signal(process, event, SignalOp::Set(0))?;
    }
    Ok(Ok(Notice { base: area.base, event }))
}

/// 要求が済んだ: 結果を書き、イベントをシグナルにする。
///
/// # 契約
/// - 拒む: 書けなければ access violation の返事
/// - 後: Internal が `status`、InternalHigh が `count`、イベントがシグナル @test(sake::guests overlap::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 結果を書いた後で合図を送る途中で止まる
///
/// 篩型で絞らない: 転送量はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Notice, Status, u32) -> Result<Result<(), Reply>, End>)]
pub(super) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Notice, status: Status, count: u32) -> Result<Result<(), Reply>, End> {
    if let Err(reply) = ctx.write_or_raise(notice.base, &words(status.code(), count))? {
        return Ok(Err(reply));
    }
    if let Some(event) = notice.event {
        ctx.raise_signal(event)?;
    }
    Ok(Ok(()))
}

/// 待たずに済んだか、待ちの解けた要求の答え。
///
/// # 契約
/// - 拒む: イベントに合図を送れなければ `End`
/// - 後: OVERLAPPED があれば [`settled`] の結果を書き、成功なら TRUE (最後のエラーは変えない)、失敗はその最後のエラーで FALSE。書けなければ access violation @test(sake::guests overlap::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 結果を書いた後で止まる
///
/// 篩型で絞らない: 転送量はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Option<Notice>, Status, u32) -> Result<Reply, End>)]
pub(super) fn finished(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Option<Notice>, status: Status, count: u32) -> Result<Reply, End> {
    if let Some(notice) = notice
        && let Err(reply) = settled(ctx, notice, status, count)?
    {
        return Ok(reply);
    }
    match status.error() {
        Some(error) => ctx.fail(error, FALSE),
        None => Ok(Reply::Return(TRUE)),
    }
}

/// 記憶域の読み書きが `error` で (`None` は成功で) 済んだときの Internal の値。
///
/// # 契約
/// - 後: 記憶域が返す最後のエラーなら [`Status::error`] で元に戻る値、他 (読む間に触れなくなったバッファ) は STATUS_ACCESS_VIOLATION @kani(settled_transfers_keep_their_error) @test(sake::guests overlap::the_default_host_matches_windows)
///
/// 篩型で絞らない: NTSTATUS の値は [`Status`] の宣言が決める (対応は Kani で確かめる)
#[flux_rs::spec(fn(Option<WinError>) -> u32)]
pub(in crate::win) const fn transferred(error: Option<WinError>) -> u32 {
    match error {
        None => Status::Success.code(),
        Some(HANDLE_EOF) => Status::EndOfFile.code(),
        Some(WinError::OPERATION_ABORTED) => Status::Cancelled.code(),
        Some(WinError::ACCESS_DENIED) => Status::AccessDenied.code(),
        Some(_) => STATUS_ACCESS_VIOLATION,
    }
}

/// Internal と InternalHigh のバイト列。
///
/// # 契約
/// - 後: 下の 4 バイトが `status`、上の 4 バイトが `count` @test(sake::guests overlap::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットの組み立ては Flux で追えない (docs/flux.md)
#[flux_rs::spec(fn(u32, u32) -> [u8; 8])]
pub(in crate::win) const fn words(status: u32, count: u32) -> [u8; 8] {
    let [a, b, c, d] = status.to_le_bytes();
    let [e, f, g, h] = count.to_le_bytes();
    [a, b, c, d, e, f, g, h]
}

/// 待つ間、イベントを保持する (ハンドルが閉じられても、済んだときに同じイベントをシグナルにする)。
///
/// # 契約
/// - 拒む: 保持できなければ `End`
/// - 後: イベントがあれば、保持を一つ足す @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kome の保持の失敗に従う
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Notice) -> Result<(), End>)]
pub(super) fn kept(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Notice) -> Result<(), End> {
    let process = ctx.process();
    match notice.event {
        Some(event) => Ok(ctx.env().kernel.retain_object(process, event)?),
        None => Ok(()),
    }
}

/// 待ちが済んだので、[`kept`] のイベントを放す。
///
/// # 契約
/// - 拒む: 放せなければ `End`
/// - 後: イベントがあれば、保持を一つ減らす @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kome が手放す途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Notice) -> Result<(), End>)]
pub(super) fn left(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Notice) -> Result<(), End> {
    let process = ctx.process();
    match notice.event {
        Some(event) => Ok(ctx.env().kernel.release_object(process, event)?),
        None => Ok(()),
    }
}

/// 読み書きの始まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Start {
    /// OVERLAPPED の位置。
    At(u64),
    /// 今の位置。
    Here,
    /// ファイルの終わり (追記)。
    End,
}

/// OVERLAPPED の位置の語が指す始まり。
///
/// # 契約
/// - 拒む: 符号つきの 64 ビットで負の値なら `None` (ERROR_INVALID_PARAMETER)。ただし -2 は今の位置、書き込みの -1 は追記
/// - 後: 他は 64 ビットの位置 @kani(overlapped_offsets_are_signed) @test(sake::guests overlapedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットの組み立ては Flux で追えない (docs/flux.md)
#[flux_rs::spec(fn([u32; 2], bool) -> Option<Start>)]
pub(super) fn start([low, high]: [u32; 2], reading: bool) -> Option<Start> {
    let at = u64::from(high) << 32 | u64::from(low);
    match at.cast_signed() {
        0.. => Some(Start::At(at)),
        -2 => Some(Start::Here),
        -1 if !reading => Some(Start::End),
        i64::MIN..=-1 => None,
    }
}

/// 読み書きの OVERLAPPED があれば、そのイベントと位置を確かめて要求を始める。
///
/// # 契約
/// - 拒む: [`opened`] の拒むもの
/// - 後: 無ければ `None`、あれば結果を書く所と始まり。イベントでないハンドルは ERROR_INVALID_HANDLE、扱えない位置はイベントをシグナルでなくした後で ERROR_INVALID_PARAMETER @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`opened`] に従う
/// - 順序: イベント → 位置
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Option<Area>, bool) -> Result<Result<Option<(Notice, Start)>, WinError>, End>)]
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, area: Option<Area>, reading: bool) -> Result<Result<Option<(Notice, Start)>, WinError>, End> {
    let Some(area) = area else { return Ok(Ok(None)) };
    Ok(opened(ctx, api, area)?.and_then(|notice| Ok(Some((notice, start(area.offset, reading).ok_or(WinError::INVALID_PARAMETER)?)))))
}

/// `at` から `len` バイトの終わりが、ファイルの位置に収まるか。
///
/// # 契約
/// - 後: 終わりが符号つきの 64 ビットに収まるか @kani(overlapped_offsets_are_signed)
///
/// 篩型で絞らない: 収まりは符号つきと符号なしの混ざった和の性質で、Kani で確かめる
#[flux_rs::spec(fn(u64, u32) -> bool)]
pub(super) fn fits(at: u64, len: u32) -> bool {
    match at.checked_add(u64::from(len)) {
        Some(end) => end <= i64::MAX.cast_unsigned(),
        None => false,
    }
}

#[cfg(kani)]
mod proofs;
