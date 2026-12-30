//! xinput9_1_0 の関数の表。処理は [`sake_xinput_core::pads`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_xinput_core::pads::{Pads, Version, about_pad, get_capabilities, get_dsound_audio_device_guids};
use crate::xinput1_4::{Xinput, pads};

/// この版の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Xinput>) -> Pads<'a> {
    pads(ctx, Version::V9_1_0)
}

/// 実装している xinput9_1_0 の関数。
pub static APIS: [Api; 4] = [
    api!(Xinput9_1_0, "XInputGetState", narrow pure(view) about_pad),
    api!(Xinput9_1_0, "XInputSetState", narrow pure(view) about_pad),
    api!(Xinput9_1_0, "XInputGetCapabilities", narrow pure(view) get_capabilities),
    api!(Xinput9_1_0, "XInputGetDSoundAudioDeviceGuids", narrow pure(view) get_dsound_audio_device_guids),
];
