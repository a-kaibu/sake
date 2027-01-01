//! xaudio2_8.dll のエンジンを作る関数の表。Windows では二つとも xaudio2_9.dll の関数への転送。

use sake::win::api::{Api, api};

use sake_xaudio2_core::control::objects;

use crate::xaudio2_9::{controlling, meter_calls};
use sake_xaudio2_core::volume_meter::objects as meter;

/// 実装している xaudio2_8 のエンジンを作る関数。
pub(super) static APIS: [Api; 3] = [
    api!(Xaudio2_8, "CreateAudioVolumeMeter", narrow step(meter_calls) meter::Create),
    api!(Xaudio2_8, "XAudio2Create", narrow step(controlling) objects::Create),
    api!(Xaudio2_8, "XAudio2CreateWithVersionInfo", narrow step(controlling) objects::CreateWithVersion),
];
