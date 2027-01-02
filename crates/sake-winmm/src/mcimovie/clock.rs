//! 動画を仮想の時計に沿って進めるスレッド。

use sake::win::step::ended;
use sake_winmm_core::effect::Effects;
use sake_winmm_core::movie::run;
use kome::{Deadline, Instant, ObjectId, SignalOp, ThreadId};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use super::super::chime;
use super::super::needs::{self, Service};
use super::super::Winmm;
use super::super::api::RETRIES;
use super::super::mciwave;
use super::*;

/// 動画を今まで進める ([`Device::advance`])。
///
/// # 契約
/// - 拒む: 復号できない所に来れば `Unsupported`、絵を映せないか知らせを積めなければ `End`
/// - 後: 進んでいれば今の時刻まで進めて次に進める時刻。装置が無いか、止まっているか、今終わったなら `None` @test(sake::guests mcivideo::the_default_host_matches_windows)
pub(super) fn advance(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Option<Instant>, End> {
    let now = ctx.now();
    let mut effects = Effects::default();
    let next = run::advance(&mut ctx.dll_mut().movies, now, &mut effects).map_err(|halt| ended(API, halt))?;
    mciwave::apply(ctx, effects)?;
    Ok(next)
}

/// 映像と音のスレッド。まだ無ければ作る。
///
/// # 契約
/// - 拒む: スレッドを作れなければ `Limit`
/// - 後: プロセスに一つのスレッドと、それを起こす資源 @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
pub(in super::super) fn service_thread(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(ThreadId, ObjectId), End> {
    if let Some(service) = ctx.dll().movies.service {
        return Ok(service);
    }
    let service = needs::spawn_service(ctx, Service::Movie, 0)?;
    ctx.dll_mut().movies.service = Some(service);
    Ok(service)
}

/// 映像と音のスレッドを (無ければ作って) 起こす。
///
/// # 契約
/// - 拒む: スレッドを作れなければ `Limit`、kome の失敗なら `End`
/// - 後: 起こす印が立つ @test(sake::guests mcistop::the_default_host_matches_windows)
pub fn wake(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    let (_, wake) = service_thread(ctx)?;
    let process = ctx.process();
    ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
    Ok(())
}

/// 映像と音のスレッドの一回分: 動画と WAVE の装置を今まで進め、次に進める時刻か、起こされるまで待つ。
///
/// # 契約
/// - 拒む: 動画を進められないか、待ちが何も無いのに解け続ければ `End`
/// - 後: 次の時刻か起こす印の待ち @test(sake::guests mcivideo::the_default_host_matches_windows)
pub fn serve(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    for _ in 0..RETRIES {
        let sounds = mciwave::advance_all(ctx)?.into_iter().chain(chime::advance(ctx)?).min();
        let deadline = match (advance(ctx)?, sounds) {
            (Some(movie), Some(wave)) => Deadline::At(movie.min(wave)),
            (Some(next), None) | (None, Some(next)) => Deadline::At(next),
            (None, None) => Deadline::Never,
        };
        let (winmm, _, env) = ctx.parts();
        let (_, wake) = winmm.movies.service.ok_or(state("映像のスレッドが無い"))?;
        if let Some(blocked) = needs::sleep(env, thread, wake, deadline)? {
            return Ok(blocked);
        }
    }
    Err(state("映像のスレッドの待ちが何も無いのに解け続けた"))
}
