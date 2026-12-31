//! IMediaEvent の知らせの取り出し方と、窓への知らせの設定。

use kome::Deadline;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, Millis, Number};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::error::WinError;
use super::super::Quartz;
use super::super::music::graph;
use super::super::needs;
use super::*;
use sake_quartz_core::events::{reschedule, sync};

/// IMediaEvent::GetEvent。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 一番古い出来事の番号を書き、値の二つに 0 を書いて S_OK。出来事が無く待たないか期限が来れば番号も 0 で E_ABORT。他は出来事か期限まで呼んだスレッドを止める @test(sake::guests graphevent::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Va, Va, Va, Millis)) -> Result<Reply, End>)]
pub(crate) fn get_event(ctx: &mut Ctx<'_, '_, Quartz>, (this, code, first, second, millis): (ComObject, Va, Va, Va, Millis)) -> Result<Reply, End> {
    const API: &str = "IMediaEvent::GetEvent";
    acted(ctx, API, |view, effects| sync(view, this, effects))?;
    let out = Out { code, first, second, until: None };
    if let Some(reply) = taken(ctx, API, this.0, out)? {
        return Ok(reply);
    }
    if millis.0 == 0 {
        return told(ctx, out, 0, E_ABORT);
    }
    let until = match needs::deadline(ctx, millis.0) {
        Deadline::Never => None,
        Deadline::At(at) => Some(at),
    };
    block(ctx, API, this.0, Out { until, ..out })
}

/// IMediaEventEx::SetNotifyWindow。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 宛先が NULL なら投函をやめ、他は覚えて、並んだ出来事があれば一つ投函して最後のエラーを 0 にする。以後は並ぶたびに一つ投函する。S_OK @test(sake::guests graphevent::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Number, Number, Number)) -> Result<Reply, End>)]
pub(crate) fn set_notify_window(ctx: &mut Ctx<'_, '_, Quartz>, (this, hwnd, message, data): (ComObject, Number, Number, Number)) -> Result<Reply, End> {
    const API: &str = "IMediaEventEx::SetNotifyWindow";
    acted(ctx, API, |view, effects| sync(view, this, effects))?;
    let window = (hwnd.0 != 0).then_some(Window { hwnd: hwnd.0, message: message.0, data: data.0 });
    graph(ctx, API, this.0)?.window = window;
    let Some(window) = window else { return Ok(Reply::Return(S_OK)) };
    if graph(ctx, API, this.0)?.service.is_none() {
        let (thread, wake) = needs::spawn_notifier(ctx)?;
        ctx.dll_mut().services.insert(thread, (this.0, wake));
        graph(ctx, API, this.0)?.service = Some((thread, wake));
    }
    acted(ctx, API, |view, effects| reschedule(view, this, effects))?;
    if queued(ctx, API, this.0)? {
        needs::post(ctx, window.hwnd, window.message, window.data)?;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(S_OK))
}

/// 出来事が列に残っているか。
fn queued(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<bool, End> {
    let Some((stream, _)) = graph(ctx, api, this)?.song else { return Ok(false) };
    Ok(ctx.dll().notices.get(&stream).is_some_and(|queue| !queue.is_empty()))
}
