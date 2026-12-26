//! xaudio2_7.dll: DirectX SDK の XAudio2。CoCreateInstance で作り、状態と処理は [`super::xaudio2_9`] のもの。

use sake::win::api::Api;
use sake::win::companions::Deed;
use sake::win::leaf::{Aggregation, Class, Maker, enter};
use sake::win::ole32::com::guid;

use crate::xaudio2_9::{create_legacy, legacy_vtables};

sake::win::leaf::leaf!(Xaudio2_7, interfaces &legacy_vtables::INTERFACES, classes &CLASSES);

/// CLSID_XAudio2 (2.7) {5A508685-A254-4FBA-9B82-9A24B00306AF}。
const CLSID_XAUDIO27: [u8; 16] = guid(0x5A50_8685, 0xA254, 0x4FBA, [0x9B, 0x82, 0x9A, 0x24, 0xB0, 0x03, 0x06, 0xAF]);

/// CoCreateInstance で作れるクラス。
static CLASSES: [Class; 1] = [Class {
    ids: &[CLSID_XAUDIO27],
    deed: Deed::XaudioClass,
    aggregation: Aggregation::Unmeasured,
    make: Maker(|loans, process, at, _, iid| create_legacy(&mut enter(loans, process, at)?, iid)),
}];

/// この DLL の関数の表。export は COM の DLL の入口だけで、互換層は持たない。
static TABLES: &[&[Api]] = &[];
