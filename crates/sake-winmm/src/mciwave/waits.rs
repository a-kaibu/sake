//! 装置の終わりを待つ、待ちの作り方と起きた後の続き。

use sake_save::Save;
use kome::{Deadline, Interruptible, ObjectId, SignalMode, SignalOp, SignalSpec, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::win::api::Dll;
use sake::win::ctx::Ctx;
use sake::win::{Pending, Reply, state};
use sake_winmm_core::wave::play::Travel;
use super::super::Winmm;
use super::super::mci;
use super::*;

/// 再生の終わりを待つスレッドの、待った後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Waited {
    /// 成功を答える。
    #[save(1)]
    Answer,
    /// 鳴らすために開いた装置を閉じて成功を答える (最後のエラーは変えない)。
    #[save(2)]
    Close(#[save(1)] u32),
}

/// 再生の終わりを待つスレッドを起こす。
///
/// # 契約
/// - 拒む: 印を立てられなければ `End`
/// - 後: 待つ資源があれば立っている @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<(), End>)]
pub(super) fn finish_waits(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<(), End> {
    let ended = deck(ctx, id)?.ended;
    let process = ctx.process();
    let Some(ended) = ended else { return Ok(()) };
    ctx.env().kernel.signal(process, ended, SignalOp::Set(1))?;
    Ok(())
}

/// 番号 `id` の装置の再生の終わりを待つ。
///
/// # 契約
/// - 拒む: 資源を作れなければ `Limit`、待ちを登録できなければ `End`
/// - 後: 鳴っていれば、終わるか止まるまでスレッドを止める。鳴っていなければ、直ちに待った後の答え @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Waited) -> Result<Reply, End>)]
pub(super) fn wait(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, then: Waited) -> Result<Reply, End> {
    let thread = ctx.thread();
    let process = ctx.process();
    let Deck { travel, ended, .. } = deck(ctx, id)?;
    let (playing, known) = (matches!(travel, Travel::Playing { .. }), *ended);
    if !playing {
        return after_wait(ctx, then);
    }
    let object = match known {
        Some(object) => {
            ctx.env().kernel.signal(process, object, SignalOp::Set(0))?;
            object
        }
        None => made(ctx, id)?,
    };
    match or_limit(ctx.env().kernel.wait(thread, &[object], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => {
            ctx.dll_mut().decks.waits.insert(thread, then);
            Ok(Reply::Block(Pending::Leaf(Dll::Winmm)))
        }
        Ok(WaitStart::Done(_)) => Err(state("立っていない印の待ちが直ちに解けた")),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 番号 `id` の装置の、再生の終わりを待つ資源を作る。
///
/// # 契約
/// - 拒む: 作れなければ `Limit`
/// - 後: 立っていない、待っても消えない印を装置に覚える @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で装置が無いと分かる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<ObjectId, End>)]
pub(super) fn made(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<ObjectId, End> {
    let process = ctx.process();
    let object = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)))?.map_err(End::Limit)?;
    deck(ctx, id)?.ended = Some(object);
    Ok(object)
}

/// 再生の終わりを待った後の答え。
///
/// # 契約
/// - 拒む: 装置を閉じられなければ `End`
/// - 後: 鳴らすために開いた装置なら閉じて (最後のエラーは変えない)、他は最後のエラーを 0 にして、0 @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn after_wait(ctx: &mut Ctx<'_, '_, Winmm>, then: Waited) -> Result<Reply, End> {
    match then {
        Waited::Answer => mci::succeed(ctx),
        Waited::Close(id) => {
            if ctx.dll().decks.open(id) {
                drop_deck(ctx, id)?;
            }
            Ok(Reply::Return(0))
        }
    }
}

/// 再生の終わりの待ちが解けた。
///
/// # 契約
/// - 拒む: 覚えていない待ちは `End`
/// - 後: [`after_wait`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`after_wait`] の失敗
pub fn woken(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let then = ctx.dll_mut().decks.waits.remove(&thread).ok_or(state("覚えていない再生の終わりの待ち"))?;
    after_wait(ctx, then)
}

/// 再生の終わりを待って成功を答える (play の wait)。
///
/// # 契約
/// - 拒む: [`wait`] の拒むもの
/// - 後: 終わるか止まるまでスレッドを止めて、0 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`wait`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Reply, End>)]
pub fn wait_for_end(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<Reply, End> {
    wait(ctx, id, Waited::Answer)
}
