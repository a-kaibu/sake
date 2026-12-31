//! xaudio2_8.dll の X3DAudio の関数の表。Windows では二つとも xaudio2_9.dll の関数への転送。処理は [`sake_media_core::x3daudio::calls`]。

use sake::win::api::{Api, api};
use sake_media_core::x3daudio::calls::{Calculate, Initialize};
use crate::x3daudio1_7::api::x3d;

/// 実装している xaudio2_8 の X3DAudio の関数。
pub static APIS: [Api; 2] = [
    api!(Xaudio2_8, "X3DAudioInitialize", cdecl portable step(x3d) Initialize<true>),
    api!(Xaudio2_8, "X3DAudioCalculate", cdecl portable step(x3d) Calculate<true>),
];
