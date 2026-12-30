//! xinput1_3 の関数の表。処理は [`sake_xinput_core::pads`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_xinput_core::pads::{Pads, Version, about_pad, enable, get_battery_information, get_capabilities, get_dsound_audio_device_guids, get_keystroke};
use crate::xinput1_4::{Xinput, pads};

/// この版の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Xinput>) -> Pads<'a> {
    pads(ctx, Version::V1_3)
}

/// 実装している xinput1_3 の関数。
pub static APIS: [Api; 8] = [
    api!(Xinput1_3, "XInputGetState", narrow pure(view) about_pad),
    api!(Xinput1_3, "XInputSetState", narrow pure(view) about_pad),
    api!(Xinput1_3, "XInputGetCapabilities", narrow pure(view) get_capabilities),
    api!(Xinput1_3, "XInputEnable", narrow pure(view) enable),
    api!(Xinput1_3, "XInputGetBatteryInformation", narrow pure(view) get_battery_information),
    api!(Xinput1_3, "XInputGetKeystroke", narrow pure(view) get_keystroke),
    api!(Xinput1_3, "XInputGetStateEx", narrow pure(view) about_pad),
    api!(Xinput1_3, "XInputGetDSoundAudioDeviceGuids", narrow pure(view) get_dsound_audio_device_guids),
];
