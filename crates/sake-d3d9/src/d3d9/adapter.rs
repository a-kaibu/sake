//! Windows 実機 (CI の描画装置 Microsoft Basic Render Driver) の Direct3D 9 のアダプターの答えの表。
//! 引き方は [`sake_d3d9_core::d3d9::adapter`]。
//!
//! 表は guest/d3d9caps.golden と guest/d3d9init.golden から build/d3d9.rs が作る。

use sake_d3d9_core::common::{Answer, Identifier};
use sake_d3d9_core::common::queries::Columns;
use sake_d3d9_core::d3d9::adapter::{Caps, Tables};

include!(concat!(env!("OUT_DIR"), "/d3d9_table.rs"));

/// 測った答えの表。
pub(super) static TABLES: Tables = Tables {
    identifiers: &IDENTIFIERS,
    modes: &MODES,
    display_mode: DISPLAY_MODE,
    display_formats: &DISPLAY_FORMATS,
    columns: Columns { uses: &USES, formats: &FORMATS, depth_formats: &DEPTH_FORMATS, depths: &DEPTHS },
    adapter_caps: &ADAPTER_CAPS,
    types: &TYPES,
    samples: &SAMPLES,
    conversions: &CONVERSIONS,
    device_caps: &DEVICE_CAPS,
};
