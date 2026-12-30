//! waveOut の装置の説明・音量・番号・メッセージの表。処理は [`sake_winmm_core::waveinfo`]。変わった音の大きさはホストへ渡す。

use sake::end::End;
use sake::host::{Output, Sound};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_winmm_core::volume::Louder;
use sake_winmm_core::wave::open::Route;
use sake_winmm_core::waveinfo::{
    Opening, SetVolume, Waving, wave_out_get_dev_caps_a, wave_out_get_dev_caps_w, wave_out_get_id, wave_out_get_volume, wave_out_message,
};

use super::{Wave, Winmm};
use super::views::sounding;

/// 実装している関数。
pub static APIS: [Api; 6] = [
    api!(Winmm, "waveOutGetDevCapsA", narrow pure(waving) wave_out_get_dev_caps_a::<Wave>, loads Unmeasured),
    api!(Winmm, "waveOutGetDevCapsW", narrow pure(waving) wave_out_get_dev_caps_w::<Wave>, loads Unmeasured),
    api!(Winmm, "waveOutGetID", narrow pure(waving) wave_out_get_id::<Wave>),
    api!(Winmm, "waveOutGetVolume", narrow pure(waving) wave_out_get_volume::<Wave>, loads Unmeasured),
    api!(Winmm, "waveOutMessage", narrow pure(waving) wave_out_message::<Wave>, loads Unmeasured),
    api!(Winmm, "waveOutSetVolume", narrow step(waving) SetVolume<Wave>, loads Unmeasured),
];

impl Opening for Wave {
    fn route(&self) -> Option<Route> {
        (!self.closed).then_some(self.route)
    }
}

/// waveOut の装置の関数の借りる状態。
fn waving<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Waving<'a, Wave> {
    let (guest, winmm, speakers) = sounding(ctx);
    let notifies = winmm.mixers.notifies();
    Waving { guest, waves: &winmm.waves, speakers, loudness: &mut winmm.loudness, notifies }
}

impl Carry<Winmm> for Louder {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let (_, _, env) = ctx.parts();
        env.outputs.push(Output::Sound(Sound::Volume { left: self.0.left(), right: self.0.right() }));
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("音の大きさはその場で渡す"))
    }
}
