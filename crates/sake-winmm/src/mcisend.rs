//! MCI の命令の表の行と、[`sake_winmm_core::send`] の頼みの運び方。

use core::fmt::Debug;

use kome::{Deadline, SignalMode, SignalOp, SignalSpec, WaitMode};
use sake::end::{End, or_limit};
use sake::run::Speakers;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep, ended};
use sake::win::{Reply, state};
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;
use sake_winapi::wait::{Signals, Wait};
use sake_winmm_core::movie::device::Stage;
use sake_winmm_core::movie::run;
use sake_winmm_core::send::{Desk, Located, MciAsk, MciReply, SendCommandA, SendCommandW, SendStringA, SendStringW};

use super::{Winmm, mcimovie, mciwave, needs};

pub static APIS: [Api; 4] = [
    api!(Winmm, "mciSendCommandA", step(desk) SendCommandA, loads Unmeasured),
    api!(Winmm, "mciSendCommandW", step(desk) SendCommandW, loads Unmeasured),
    api!(Winmm, "mciSendStringA", step(desk) SendStringA, loads Unmeasured),
    api!(Winmm, "mciSendStringW", step(desk) SendStringW, loads Unmeasured),
];

/// MCI の命令の借りる状態。
fn desk<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Desk<'a> {
    let process = ctx.process();
    let thread = ctx.thread();
    let now = ctx.now();
    let wide = ctx.view().is_wide();
    let (winmm, core, env) = ctx.parts();
    Desk {
        guest: Guest::new(env, process),
        waves: &mut winmm.decks,
        movies: &mut winmm.movies,
        mci: &mut winmm.mci,
        thread,
        now,
        audible: core.speakers == Speakers::Virtual,
        no_output: core.speakers == Speakers::None,
        code_page: core.code_page,
        wide,
    }
}

/// 別の頼みの運び手が始めた結果を、この頼みの答えにする。
fn mapped<R, N>(carried: Carried<R, N>, reply: impl FnOnce(R) -> MciReply) -> Carried<MciReply, N> {
    match carried {
        Carried::Now(got, keep) => Carried::Now(reply(got), keep),
        Carried::Later(next) => Carried::Later(next),
    }
}

/// 映すウィンドウを決めて、ウィンドウを作る。
///
/// # 契約
/// - 拒む: [`run::aimable`] の拒むもの
/// - 後: 映すウィンドウを覚え、舞台を隠す @test(sake::guests mcivideo::the_default_host_matches_windows)
fn aim(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, target: Hwnd) -> Result<Reply, End> {
    let client = needs::client_size(ctx, target);
    run::aimable(&mut ctx.dll_mut().movies, client).map_err(|halt| ended(api, halt))?;
    let (thread, _) = mcimovie::service_thread(ctx)?;
    let screen = needs::open_screen(ctx, thread, target)?;
    let player = ctx.dll_mut().movies.player.as_mut().ok_or(state("動画の装置が無い"))?;
    player.stage = Some(Stage { target, screen });
    needs::hide_stage(ctx, target)
}

impl Carry<Winmm> for MciAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<MciReply, N>, End> {
        let api = keep.api();
        let reply = match self {
            MciAsk::Text { at, chars } => match needs::command_text(ctx, api, at, chars)? {
                Ok(text) => MciReply::Text(text),
                Err(raised) => return Ok(Carried::Later(raised)),
            },
            MciAsk::WaveFile(name) => {
                let (path, full) = needs::wave_file(ctx, api, &name)?;
                MciReply::WaveFile(Located { path, full })
            }
            MciAsk::MoviePath(at) => match needs::movie_path(ctx, api, at)? {
                Ok(path) => MciReply::MoviePath(path),
                Err(raised) => return Ok(Carried::Later(raised)),
            },
            MciAsk::Read(read) => return Ok(mapped(read.carry(ctx, keep)?, MciReply::Read)),
            MciAsk::Wait(signal) => {
                let wait = Wait { signals: Signals::One(signal), mode: WaitMode::Any, deadline: Deadline::Never, alertable: false };
                return Ok(mapped(wait.carry(ctx, keep)?, MciReply::Woken));
            }
            MciAsk::Effects(effects) => {
                mciwave::apply(ctx, effects)?;
                MciReply::Done
            }
            MciAsk::NewSignal => {
                let process = ctx.process();
                MciReply::Signal(or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)))?.map_err(End::Limit)?)
            }
            MciAsk::Reset(signal) => {
                let process = ctx.process();
                ctx.env().kernel.signal(process, signal, SignalOp::Set(0))?;
                MciReply::Done
            }
            MciAsk::Show(target) => return Ok(Carried::Later(needs::show_stage(ctx, target)?)),
            MciAsk::Close(stage) => return Ok(Carried::Later(needs::close_screen(ctx, stage.target, stage.screen)?)),
            MciAsk::Aim(target) => return Ok(Carried::Later(aim(ctx, api, target)?)),
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<MciReply, End> {
        match arrived {
            Arrived::Woken(woken) => Ok(MciReply::Woken(woken)),
            Arrived::Whole(read) => Ok(MciReply::Read(read.map(<[u8]>::to_vec))),
            Arrived::Returned(..) | Arrived::Long(..) => Err(state("MCI の命令が頼んでいない手続きの戻り")),
        }
    }
}
