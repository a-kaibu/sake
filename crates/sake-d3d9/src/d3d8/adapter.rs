//! Windows 実機 (CI の描画装置 Microsoft Basic Render Driver) の Direct3D 8 のアダプターの答えの表。
//! 引き方は [`sake_d3d9_core::d3d8::adapter`]。
//!
//! 表は guest/d3d8caps.golden と guest/d3d8init.golden から build/d3d8.rs が作る。

use sake_d3d9_core::common::{Answer, Identifier};
use sake_d3d9_core::common::queries::Columns;
use sake_d3d9_core::d3d8::adapter::{Caps, Tables};

include!(concat!(env!("OUT_DIR"), "/d3d8_table.rs"));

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
    device_caps: &DEVICE_CAPS,
};
