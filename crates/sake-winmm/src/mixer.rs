//! ミキサーの関数の表。処理は [`sake_winmm_core::mixer`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_winmm_core::mixer::{
    Adjusting, Identity, Mixing, SetControlDetails, mixer_close, mixer_get_control_details_a, mixer_get_dev_caps_a, mixer_get_id, mixer_get_line_controls_a, mixer_get_line_controls_w, mixer_get_line_info_a, mixer_get_line_info_w,
    mixer_get_num_devs, mixer_open,
};

use super::{Wave, Winmm};

use super::views::sounding;

/// 実装しているミキサーの関数。
pub static APIS: [Api; 12] = [
    api!(Winmm, "mixerGetNumDevs", pure(mixing) mixer_get_num_devs, loads WaveDevices),
    api!(Winmm, "mixerOpen", pure(mixing) mixer_open, loads Unmeasured),
    api!(Winmm, "mixerClose", pure(mixing) mixer_close),
    api!(Winmm, "mixerGetDevCapsA", pure(mixing) mixer_get_dev_caps_a),
    api!(Winmm, "mixerGetLineInfoA", pure(mixing) mixer_get_line_info_a),
    api!(Winmm, "mixerGetLineControlsA", pure(mixing) mixer_get_line_controls_a),
    api!(Winmm, "mixerGetControlDetailsA", pure(mixing) mixer_get_control_details_a),
    api!(Winmm, "mixerGetID", pure(identity) mixer_get_id::<Wave>, loads Unmeasured),
    api!(Winmm, "mixerGetLineInfoW", pure(mixing) mixer_get_line_info_w),
    api!(Winmm, "mixerGetLineControlsW", pure(mixing) mixer_get_line_controls_w),
    api!(Winmm, "mixerGetControlDetailsW", pure(mixing) mixer_get_control_details_a),
    api!(Winmm, "mixerSetControlDetails", step(adjusting) SetControlDetails),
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

/// mixerGetID の借りる状態。
fn identity<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Identity<'a, Wave> {
    let (guest, winmm, speakers) = sounding(ctx);
    Identity { guest, mixers: &winmm.mixers, waves: &winmm.waves, midi: &winmm.midi, speakers }
}
