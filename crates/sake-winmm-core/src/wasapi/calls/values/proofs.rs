//! 終端を引く引数と名前の項目の証明。Windows 実機との照合は guest/wasapidev.c の縦断試験。

use super::{ANY_STATE, Asked, DEVICE_KEYS, INTERFACE_KEYS, Property, Listing, listed};
use sake_winapi::error::WinError;

/// 任意の向きと状態で: 受けないのは向きが 3 以上か状態の語が範囲の外のときだけで、入力だけを求めるのは向き 1 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn wasapi_asked() {
    let (flow, states): (u32, u32) = (kani::any(), kani::any());
    let bad = flow >= 3 || states == 0 || states > ANY_STATE;
    match listed(Listing { flow, states }) {
        Ok(Asked::Refused) => assert!(bad),
        Ok(Asked::Microphones) => assert!(!bad && flow == 1),
        Ok(Asked::Speakers) => assert!(!bad && flow != 1),
        Err(_) => assert!(!bad && states != 1 && states != ANY_STATE),
    }
}

/// 任意の束と番号で: 答える項目は二つの束の三つだけで、最後のエラーを残すのは終端の説明だけ。
#[kani::proof]
#[kani::unwind(17)]
fn wasapi_properties() {
    let (set, number): ([u8; 16], u32) = (kani::any(), kani::any());
    match Property::of(&set, number) {
        Some(Property::Adapter) => assert!(set == INTERFACE_KEYS && number == 2),
        Some(Property::Description) => assert!(set == DEVICE_KEYS && number == 2),
        Some(Property::FullName) => assert!(set == DEVICE_KEYS && number == 14),
        None => {}
    }
    let property: Property = kani::any();
    assert_eq!(property.error(), if property == Property::Description { None } else { Some(WinError::SUCCESS) });
}
