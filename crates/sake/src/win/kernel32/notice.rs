//! 記憶域の要求にならない OVERLAPPED (パイプと NUL の読み書き、LockFileEx・UnlockFileEx) の、結果の置き場と済んだ知らせのイベント。
//!
//! 呼ぶと Internal が STATUS_PENDING になり、要求が装置に届いて済めば (失敗でも)、Internal に NTSTATUS、InternalHigh に
//! 転送量が入り、イベントがシグナルになる。その前に断られた要求は STATUS_PENDING を残す
//! (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。ファイルの読み書きは [`super::overlapped`] が扱う。

use sake_save::Save;
use kome::{ObjectId, SignalOp};

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{FALSE, TRUE};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::kernel32::overlapped::{Status, last_error, event_of, offset_of, pending, start_of, words};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Notice {
    /// Internal と InternalHigh の置き場。
    #[save(1)]
    pub base: Va,
    /// 済めばシグナルになるイベント。
    #[save(2)]
    pub event: Option<ObjectId>,
    /// イベントのハンドルの下位のビットが立っていて、完了ポートに知らせない。
    #[save(3, absent = false)]
    pub silent: bool,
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
    if let Err(reply) = ctx.read_or_raise::<[u32; 2]>(base)? {
        return Ok(Err(reply));
    }
    let read = ctx.read_or_raise::<[u32; 3]>(offset_of(needs::word(ctx), base))?;
    Ok(read.map(|[low, high, event]| Area { base, offset: [low, high], event }))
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
        Ok(area) => {
            let width = needs::word(ctx);
            Ok(ctx.write_or_raise(area.base, &pending(width))?.map(|()| area))
        }
        Err(reply) => Ok(Err(reply)),
    }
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
    let filled = words(needs::word(ctx), status.code(), count);
    if let Err(reply) = ctx.write_or_raise(notice.base, &filled)? {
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
    match last_error(status) {
        Some(error) => ctx.fail(error, FALSE),
        None => Ok(Reply::Return(TRUE)),
    }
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

/// 読み書きの OVERLAPPED があれば、そのイベントと位置を確かめて要求を始める。
///
/// # 契約
/// - 拒む: イベントに合図を送れなければ `End`
/// - 後: 無ければ `None`、あればイベントをシグナルでなくして結果を書く所。イベントでないハンドルは ERROR_INVALID_HANDLE、[`start_of`] の拒む位置はイベントをシグナルでなくした後で ERROR_INVALID_PARAMETER @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を送る途中で止まる
/// - 順序: イベント → 位置
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Option<Area>, bool) -> Result<Result<Option<Notice>, WinError>, End>)]
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Kernel32>, area: Option<Area>, reading: bool) -> Result<Result<Option<Notice>, WinError>, End> {
    let Some(Area { base, offset: [low, high], event }) = area else { return Ok(Ok(None)) };
    let silent = event & 1 != 0;
    let event = match event_of(ctx, event) {
        Ok(event) => event,
        Err(error) => return Ok(Err(error)),
    };
    if let Some(event) = event {
        let process = ctx.process();
        ctx.env().kernel.signal(process, event, SignalOp::Set(0))?;
    }
    // パイプと NUL は位置を使わないので、渡された位置の正しさだけを見る。
    Ok(match start_of(u64::from(low) | u64::from(high) << 32, reading, false, 0, 0) {
        Some(_) => Ok(Some(Notice { base, event, silent })),
        None => Err(WinError::INVALID_PARAMETER),
    })
}
