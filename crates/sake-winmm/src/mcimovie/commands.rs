//! 開いた動画の装置への命令の構造体を読み、答える。

use sake::end::End;
use sake::run::Speakers;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::{Guest, ended};
use sake::win::{Reply, state};
use sake_winapi::portable::MciParamsAt;
use sake_winmm_core::command::{Message, movie::movie_command};
use sake_winmm_core::effect::Effects;
use sake_winmm_core::mciparams::{CAPABILITY, RECTANGLE, STATUS};
use sake_winmm_core::movie::device::Stage;
use sake_winmm_core::movie::run::{self, Outcome, World};

use super::super::mci::fail;
use super::super::mciparams;
use super::super::needs;
use super::super::{Winmm, mciwave};
use super::clock::service_thread;
use super::*;

/// 開いている動画の装置への構造体の命令 (mciSendCommandA)。
///
/// # 契約
/// - 前: 呼んだ番号は開いている動画の装置の番号 ([`route`](sake_winmm_core::command::route::route)) @caller
/// - 拒む: [`movie_command`] の拒むものと、各々の命令の拒むものは `End`
/// - 後: 各々の命令の答え @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 各々の命令の失敗
pub(crate) fn command(ctx: &mut Ctx<'_, '_, Winmm>, message: Message, param: MciParamsAt) -> Result<Reply, End> {
    let process = ctx.process();
    let mut guest = Guest::new(ctx.env(), process);
    let asked = movie_command(&mut guest, mciparams::places(param), message).map_err(|halt| ended(API, halt))?;
    let command = match asked {
        Ok(command) => command,
        Err(code) => return fail(ctx, code),
    };
    let world = World { now: ctx.now(), audible: ctx.core().speakers == Speakers::Virtual };
    let mut effects = Effects::default();
    let outcome = run::run(&mut ctx.dll_mut().movies, command, world, &mut effects).map_err(|halt| ended(API, halt))?;
    mciwave::apply(ctx, effects)?;
    match outcome {
        Outcome::Succeeded(error) => succeed(ctx, error),
        Outcome::Failed(code) => fail(ctx, code),
        Outcome::Status(value) => {
            mciparams::write(ctx, API, param, (&STATUS, 1), value)?;
            succeed(ctx, WinError::SUCCESS)
        }
        Outcome::Capability(value) => {
            mciparams::write(ctx, API, param, (&CAPABILITY, 1), value)?;
            succeed(ctx, WinError::SUCCESS)
        }
        Outcome::Rectangle(area) => {
            for (index, value) in (1..).zip(area) {
                mciparams::write(ctx, API, param, (&RECTANGLE, index), value)?;
            }
            succeed(ctx, WinError::SUCCESS)
        }
        Outcome::Show(target) => needs::show_stage(ctx, target),
        Outcome::Close(Some(stage)) => needs::close_screen(ctx, stage.target, stage.screen),
        Outcome::Close(None) => succeed(ctx, WinError::SUCCESS),
        Outcome::Aim(target) => aim(ctx, target),
    }
}

/// 映すウィンドウを決めて、ウィンドウを作る。
///
/// # 契約
/// - 拒む: [`run::aimable`] の拒むもの
/// - 後: 映すウィンドウを覚え、舞台を隠す @test(sake::guests mcivideo::the_default_host_matches_windows)
fn aim(ctx: &mut Ctx<'_, '_, Winmm>, target: Hwnd) -> Result<Reply, End> {
    let client = needs::client_size(ctx, target);
    run::aimable(&mut ctx.dll_mut().movies, client).map_err(|halt| ended(API, halt))?;
    let (thread, _) = service_thread(ctx)?;
    let screen = needs::open_screen(ctx, thread, target)?;
    let player = ctx.dll_mut().movies.player.as_mut().ok_or(state("動画の装置が無い"))?;
    player.stage = Some(Stage { target, screen });
    needs::hide_stage(ctx, target)
}
