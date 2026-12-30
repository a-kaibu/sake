//! CreateDIBSection の使い方の証明。

use super::{DibUsage, dib_usage};

/// 使い方の分け方。
#[kani::proof]
fn gdi_dib_usage() {
    let usage: u32 = kani::any();
    let expected = match usage {
        0 => DibUsage::Rgb,
        1 => DibUsage::Palette,
        _ => DibUsage::Invalid,
    };
    assert_eq!(dib_usage(usage), expected);
}
