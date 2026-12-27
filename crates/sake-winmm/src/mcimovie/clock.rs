//! 動画を仮想の時計に沿って進めるスレッド。

use sake_winmm_core::movie::motion::Motion;
use kome::{Deadline, Duration, Instant, ObjectId, SignalOp, ThreadId};
use sake::end::End;
use sake::host::{Output, Sound};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_winmm_core::movie::Step;
use super::super::needs::{self, Service};
use super::super::Winmm;
use super::super::api::RETRIES;
use super::super::mciwave;
use super::*;

/// 再生を始めた時刻に終わりを見たとき、次に進めるまでの間。
const STARTED_TICK: Duration = Duration::from_nanos(1_000_000);

/// 進めた動画の、映して鳴らすもの。
pub(super) struct Progress {
    /// 装置の番号。
    id: u32,
    /// 進めた先の動画の時刻。
    at: Duration,
    stage: Option<Stage>,
    sounding: bool,
    step: Step,
}

/// 進んでいる動画 `player` を時刻 `now` まで進める。
///
/// # 契約
/// - 拒む: 復号できない所に来れば `Unsupported`
/// - 後: 進んでいれば、進めた先の時刻と、映す絵と鳴らす音。止まっていれば `None` @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 失敗: 変えうる player — 復号できない所の手前まで進む
pub(super) fn progress(player: &mut Player, now: Instant) -> Result<Option<Progress>, End> {
    if !matches!(player.motion, Motion::Playing { .. }) {
        return Ok(None);
    }
    let at = player.motion.position(now);
    let step = player.movie.step(at).map_err(|_| unsupported(API, WinmmCase::BrokenMovie))?;
    Ok(Some(Progress { id: player.id, at, stage: player.stage, sounding: player.sounding, step }))
}

/// 動画を今まで進める: 替わった絵を映し、鳴った音をホストへ渡す。終わりなら止めて知らせる。
///
/// # 契約
/// - 拒む: 復号できない所に来れば `Unsupported`、絵を映せないか知らせを積めなければ `End`
/// - 後: 進んでいれば今の時刻まで進めて次に進める時刻。止まっているか、今終わったなら `None` @test(sake::guests mcivideo::the_default_host_matches_windows)
pub(super) fn advance(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Option<Instant>, End> {
    let now = ctx.now();
    let Some(playing) = ctx.dll_mut().movies.player.as_mut() else { return Ok(None) };
    let Some(Progress { id, at, stage, sounding, step }) = progress(playing, now)? else { return Ok(None) };
    if let (Some(picture), Some(stage)) = (&step.picture, stage) {
        needs::show_picture(ctx, stage.screen, picture)?;
    }
    let mut wake = step.wake(at, now);
    // 再生を始めた時刻には終わらない。終わりの位置から始めた再生は、時刻が進むまで再生の状態 (guest/mcipause.golden)。
    if wake.is_none() && ctx.dll().movies.player.as_ref().is_some_and(|player| player.motion.just_started(now)) {
        wake = Some(now.checked_add(STARTED_TICK));
    }
    if sounding && !step.sound.is_empty() {
        ctx.env().outputs.push(Output::Sound(Sound::Play { stream: mciwave::stream(id), at: now, bytes: step.sound }));
    }
    if let Some(wake) = wake {
        return wake.map(Some).ok_or(state("動画の次の時刻"));
    }
    let (winmm, _, env) = ctx.parts();
    let player = player(&mut winmm.movies)?;
    player.motion = Motion::Stopped { at: player.movie.stop_at(player.ends) };
    silence(player, env);
    if let Some(target) = player.notify.take() {
        mciwave::tell(ctx, id, target, Notice::Finished)?;
    }
    Ok(None)
}

/// 映像と音のスレッド。まだ無ければ作る。
///
/// # 契約
/// - 拒む: スレッドを作れなければ `Limit`
/// - 後: プロセスに一つのスレッドと、それを起こす資源 @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn service_thread(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(ThreadId, ObjectId), End> {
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
        let deadline = match (advance(ctx)?, mciwave::advance_all(ctx)?) {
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
