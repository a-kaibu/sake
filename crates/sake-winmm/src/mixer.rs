//! ミキサーの関数の表。処理は [`sake_winmm_core::mixer`]。値の変更はホストへ音の大きさを渡すので、ここで当てる。

use sake::end::End;
use sake::guest::Va;
use sake::run::Speakers;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{Flags, Mixer};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::{self, Guest};
use sake_winmm_core::mixer::{
    Mixing, mixer_close, mixer_get_control_details_a, mixer_get_dev_caps_a, mixer_get_line_controls_a, mixer_get_line_info_a, mixer_get_num_devs, mixer_open,
    mixer_set_control_details,
};

use super::Winmm;
use super::volume::{self, Volume};

/// MMSYSERR_NOERROR。
const MMSYSERR_NOERROR: u32 = 0;

/// 実装しているミキサーの関数。
pub static APIS: [Api; 8] = [
    api!(Winmm, "mixerGetNumDevs", narrow pure(mixing) mixer_get_num_devs, loads WaveDevices),
    api!(Winmm, "mixerOpen", narrow pure(mixing) mixer_open, loads Unmeasured),
    api!(Winmm, "mixerClose", narrow pure(mixing) mixer_close),
    api!(Winmm, "mixerGetDevCapsA", narrow pure(mixing) mixer_get_dev_caps_a),
    api!(Winmm, "mixerGetLineInfoA", narrow pure(mixing) mixer_get_line_info_a),
    api!(Winmm, "mixerGetLineControlsA", narrow pure(mixing) mixer_get_line_controls_a),
    api!(Winmm, "mixerGetControlDetailsA", narrow pure(mixing) mixer_get_control_details_a),
    api!(Winmm, "mixerSetControlDetails", set_control_details),
];

/// ミキサーの関数の借りる状態。
fn mixing<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Mixing<'a> {
    let process = ctx.process();
    let (winmm, core, env) = ctx.parts();
    let speakers = matches!(core.speakers, Speakers::Virtual);
    let loudest = winmm.loudness.volume().loudest();
    Mixing { guest: Guest::new(env, process), mixers: &mut winmm.mixers, speakers, loudest }
}

/// mixerSetControlDetails。
///
/// # 契約
/// - 拒む: [`mixer_set_control_details`] の拒むもの、ウィンドウへ知らせるミキサーが開いているときの変更
/// - 後: 値が範囲の中ならプロセスの音の大きさを左右ともその値にして MMSYSERR_NOERROR (最後のエラーは変えない)。範囲の外なら変えずに MMSYSERR_NOERROR と最後のエラー ERROR_TOO_MANY_POSTS @test(sake::guests mixer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Mixer, Va, Flags)) -> Result<Reply, End>)]
fn set_control_details(ctx: &mut Ctx<'_, '_, Winmm>, args: (Mixer, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mixerSetControlDetails";
    let at = ctx.at();
    let level = match mixer_set_control_details(mixing(ctx), args) {
        Ok(level) => level,
        Err(halt) => return step::halted(API, at, halt),
    };
    match level {
        Some(level) => volume::change(ctx, API, Volume::even(level))?,
        None => ctx.set_last_error(WinError::TOO_MANY_POSTS)?,
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}
