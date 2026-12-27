//! 記憶域の要求にならない OVERLAPPED (パイプと NUL の読み書き、LockFileEx・UnlockFileEx) の、結果の置き場と済んだ知らせのイベント。
//!
//! 呼ぶと Internal が STATUS_PENDING になり、要求が装置に届いて済めば (失敗でも)、Internal に NTSTATUS、InternalHigh に
//! 転送量が入り、イベントがシグナルになる。その前に断られた要求は STATUS_PENDING を残す
//! (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。ファイルの読み書きは [`super::overlapped`] が扱う。

use sake_save::Save;
use kome::ObjectId;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{FALSE, TRUE};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::kernel32::overlapped::{Outcome, Status, last_error, words};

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
    let filled = words(needs::word(ctx), Outcome { status: status.code(), count });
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
pub fn finished(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Option<Notice>, status: Status, count: u32) -> Result<Reply, End> {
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

