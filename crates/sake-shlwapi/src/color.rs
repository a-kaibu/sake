//! 色の変換の関数の表。処理は `sake_shlwapi_core::color::calls`。

use sake::win::api::{Api, api};
use sake_shlwapi_core::color::calls::{color_adjust_luma, color_hls_to_rgb, color_rgb_to_hls};

use crate::needs::{guest, stateless};

/// 色の変換の関数。
pub static APIS: [Api; 3] = [
    api!(Shlwapi, "ColorRGBToHLS", pure(guest) color_rgb_to_hls),
    api!(Shlwapi, "ColorHLSToRGB", pure(stateless) color_hls_to_rgb),
    api!(Shlwapi, "ColorAdjustLuma", pure(stateless) color_adjust_luma),
];
