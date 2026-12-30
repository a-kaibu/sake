//! Windows Runtime の初期化の表の行 (combase の `RoInitialize`・`RoUninitialize`)。
//!
//! 全て Windows 実機 (guest/winrtinit.golden) で測った。COM の初期化 (ole32 の CoInitializeEx) と同じ回数と
//! アパートメントの種類を使い、互いに重ねられる: RoInitialize の後の CoInitializeEx は S_FALSE か RPC_E_CHANGED_MODE で、
//! RoUninitialize と CoUninitialize はどちらでも同じ回数を減らす。処理は [`sake_ole32_core::coinit::calls`]。

use sake::win::api::{Api, api};
use sake::win::ole32::coinit::entering;
use sake::win::ole32::registry::registry;
use sake_ole32::porter::Porter;
use sake_ole32_core::coinit::calls::ro_initialize;
use sake_ole32_core::coinit::leave::CoUninitialize;

use crate::combase::Combase;

/// Windows Runtime の初期化の関数。
pub static APIS: [Api; 2] = [
    api!(Combase, "RoInitialize", pure(entering::<Combase>) ro_initialize),
    api!(Combase, "RoUninitialize", step(registry, via Porter) CoUninitialize),
];
