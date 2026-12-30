//! PROPVARIANT の関数の表の行。処理は [`sake_ole32_core::propvariant`]。

use sake::win::api::{Api, api};
use sake_ole32_core::propvariant::PropVariantClear;

use crate::needs::guest;

/// PROPVARIANT の関数。
pub static APIS: [Api; 1] = [api!(Ole32, "PropVariantClear", narrow step(guest) PropVariantClear)];
