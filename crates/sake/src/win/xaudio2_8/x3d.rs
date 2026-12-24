//! xaudio2_8.dll の X3DAudio の関数の表。Windows では二つとも xaudio2_9.dll の関数への転送。

use crate::win::api::{Api, api};
use crate::win::xaudio2_9::x3d::{calculate, initialize};

/// 実装している xaudio2_8 の X3DAudio の関数。
pub static APIS: [Api; 2] = [
    api!(Xaudio2_8, "X3DAudioInitialize", typed initialize),
    api!(Xaudio2_8, "X3DAudioCalculate", typed calculate),
];
