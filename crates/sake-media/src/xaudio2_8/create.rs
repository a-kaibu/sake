//! xaudio2_8.dll のエンジンを作る関数の表。Windows では二つとも xaudio2_9.dll の関数への転送。

use sake::win::api::{Api, api};

use crate::xaudio2_9::create::{create, create_with_version};
use crate::xaudio2_9::meter::create as create_meter;

/// 実装している xaudio2_8 のエンジンを作る関数。
pub(super) static APIS: [Api; 3] = [
    api!(Xaudio2_8, "CreateAudioVolumeMeter", create_meter),
    api!(Xaudio2_8, "XAudio2Create", create),
    api!(Xaudio2_8, "XAudio2CreateWithVersionInfo", create_with_version),
];
