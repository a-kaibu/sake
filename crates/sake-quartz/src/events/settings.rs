//! IMediaEvent の知らせの取り出し方と、窓への知らせの設定。

use kome::Deadline;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Millis, Number};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::error::WinError;
use super::super::Quartz;
use super::super::cases::QuartzCase;
use super::super::music::graph;
use super::super::needs;
use super::*;

/// IMediaEvent::GetEvent。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 一番古い出来事の番号を書き、値の二つに 0 を書いて S_OK。出来事が無く待たないか期限が来れば番号も 0 で E_ABORT。他は出来事か期限まで呼んだスレッドを止める @test(sake::guests graphevent::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Va, Va, Va, Millis)) -> Result<Reply, End>)]
pub(crate) fn get_event(ctx: &mut Ctx<'_, '_, Quartz>, (this, code, first, second, millis): (ComObject, Va, Va, Va, Millis)) -> Result<Reply, End> {
    const API: &str = "IMediaEvent::GetEvent";
    sync(ctx, API, this.0)?;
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

/// IMediaEventEx::SetNotifyFlags。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、出来事の残る列がある時の AM_MEDIAEVENT_NONOTIFY は `End`
/// - 後: 0 か AM_MEDIAEVENT_NONOTIFY を覚えて S_OK、他は E_INVALIDARG @test(sake::guests graphevent::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Number)) -> Result<Reply, End>)]
pub(crate) fn set_notify_flags(ctx: &mut Ctx<'_, '_, Quartz>, (this, flags): (ComObject, Number)) -> Result<Reply, End> {
    const API: &str = "IMediaEventEx::SetNotifyFlags";
    if flags.0 & !NO_NOTIFY != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if flags.0 != 0 && notices(ctx, API, this.0)?.is_some_and(|queue| !queue.is_empty()) {
        return Err(unsupported(API, QuartzCase::NoticesDropped));
    }
    graph(ctx, API, this.0)?.flags = flags.0;
    Ok(Reply::Return(S_OK))
}

/// IMediaEventEx::SetNotifyWindow。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 宛先が NULL なら投函をやめ、他は覚えて、並んだ出来事があれば一つ投函して最後のエラーを 0 にする。以後は並ぶたびに一つ投函する。S_OK @test(sake::guests graphevent::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Number, Number, Number)) -> Result<Reply, End>)]
pub(crate) fn set_notify_window(ctx: &mut Ctx<'_, '_, Quartz>, (this, hwnd, message, data): (ComObject, Number, Number, Number)) -> Result<Reply, End> {
    const API: &str = "IMediaEventEx::SetNotifyWindow";
    sync(ctx, API, this.0)?;
    let window = (hwnd.0 != 0).then_some(Window { hwnd: hwnd.0, message: message.0, data: data.0 });
    graph(ctx, API, this.0)?.window = window;
    if window.is_none() {
        return Ok(Reply::Return(S_OK));
    }
    if graph(ctx, API, this.0)?.service.is_none() {
        let (thread, wake) = needs::spawn_notifier(ctx)?;
        ctx.dll_mut().services.insert(thread, (this.0, wake));
        graph(ctx, API, this.0)?.service = Some((thread, wake));
    }
    reschedule(ctx, API, this.0)?;
    if notices(ctx, API, this.0)?.is_some_and(|queue| !queue.is_empty()) {
        announce(ctx, API, this.0)?;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(S_OK))
}
