//! ミキサーの関数の表。処理は [`sake_winmm_core::mixer`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_winmm_core::mixer::{
    Adjusting, Mixing, SetControlDetails, mixer_close, mixer_get_control_details_a, mixer_get_dev_caps_a, mixer_get_line_controls_a, mixer_get_line_info_a,
    mixer_get_num_devs, mixer_open,
};

use super::Winmm;
use super::views::sounding;

/// 実装しているミキサーの関数。
pub static APIS: [Api; 8] = [
    api!(Winmm, "mixerGetNumDevs", narrow pure(mixing) mixer_get_num_devs, loads WaveDevices),
    api!(Winmm, "mixerOpen", narrow pure(mixing) mixer_open, loads Unmeasured),
    api!(Winmm, "mixerClose", narrow pure(mixing) mixer_close),
    api!(Winmm, "mixerGetDevCapsA", narrow pure(mixing) mixer_get_dev_caps_a),
    api!(Winmm, "mixerGetLineInfoA", narrow pure(mixing) mixer_get_line_info_a),
    api!(Winmm, "mixerGetLineControlsA", narrow pure(mixing) mixer_get_line_controls_a),
    api!(Winmm, "mixerGetControlDetailsA", narrow pure(mixing) mixer_get_control_details_a),
    api!(Winmm, "mixerSetControlDetails", narrow step(adjusting) SetControlDetails),
];

/// ミキサーの関数の借りる状態。
fn mixing<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Mixing<'a> {
    let (guest, winmm, speakers) = sounding(ctx);
    let loudest = winmm.loudness.volume().loudest();
    Mixing { guest, mixers: &mut winmm.mixers, speakers, loudest }
}

/// mixerSetControlDetails の借りる状態。
fn adjusting<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Adjusting<'a> {
    let (guest, winmm, speakers) = sounding(ctx);
    let notifies = winmm.mixers.notifies();
    Adjusting { guest, mixers: &mut winmm.mixers, speakers, loudness: &mut winmm.loudness, notifies }
}
