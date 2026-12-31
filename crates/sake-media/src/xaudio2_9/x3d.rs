//! xaudio2_9.dll の X3DAudio の関数の表。処理は [`sake_media_core::x3daudio::calls`]。

use sake::win::api::{Api, api};
use sake_media_core::x3daudio::calls::{Calculate, Initialize};
use crate::x3daudio1_7::api::x3d;

/// 実装している xaudio2_9 の X3DAudio の関数。
pub static APIS: [Api; 2] = [
    api!(Xaudio2_9, "X3DAudioInitialize", cdecl portable step(x3d) Initialize<true>),
    api!(Xaudio2_9, "X3DAudioCalculate", cdecl portable step(x3d) Calculate<true>),
];
