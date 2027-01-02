use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Argument;
use sake_winapi::portable::{InterfaceAt, Portable};
use sake_winapi::word::Word;

use super::{Notification, data, delivery};
use crate::wasapi::endpoint::Volume;

#[test]
fn a_notification_carries_the_volume() {
    let mut volume = Volume::default();
    assert!(volume.set_channel(0, -96.0));
    volume.set_muted(3);
    let bytes = data([7; 16], volume);
    let words: Vec<u32> = bytes.get(16..).unwrap_or_default().as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    assert_eq!(bytes.get(..16), Some([7; 16].as_slice()));
    assert_eq!(words, [3, 1.0_f32.to_bits(), 2, 0, 1.0_f32.to_bits()]);
}

proptest! {
    #[test]
    fn prop_a_delivery_calls_the_fourth_slot(target: u32, byte: u8) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x140).map(|at| (at, 0)).collect();
        let mut guest = Guest::sole(&mut memory);
        guest.write(Va::new(0x100), &0x110_u32.to_le_bytes()).expect("mapped");
        guest.write(Va::new(0x11c), &target.to_le_bytes()).expect("mapped");
        let invoke = delivery(&mut guest, Notification { listener: InterfaceAt::narrow(Va::new(0x100)), data: vec![byte], due: kome::Instant::ZERO }).expect("readable");
        prop_assert_eq!(invoke.target, target);
        prop_assert_eq!(invoke.args, vec![Argument::Value(0x100), Argument::Block(vec![byte])]);
    }
}

#[test]
fn a_notification_calls_on_notify() {
    let mut memory: BTreeMap<u32, u8> = (0x100..0x140).map(|at| (at, 0)).collect();
    let mut guest = Guest::sole(&mut memory);
    // 相手の 0 番地からの四語目 (OnNotify) が呼ぶ関数。
    guest.write(Va::new(0x100), &0x110_u32.to_le_bytes()).expect("mapped");
    guest.write(Va::new(0x11c), &0x4000_u32.to_le_bytes()).expect("mapped");
    let invoke = delivery(&mut guest, Notification { listener: InterfaceAt::narrow(Va::new(0x100)), data: vec![1, 2], due: kome::Instant::ZERO }).expect("readable");
    assert_eq!(invoke.target, 0x4000);
    assert_eq!(invoke.args, [Argument::Value(0x100), Argument::Block(vec![1, 2])]);
}

/// x64 の相手は、8 バイトの表の四つ目の番地を呼ぶ。
#[test]
fn a_wide_listener_is_called_through_its_wide_table() {
    let mut memory: BTreeMap<u32, u8> = (0x100..0x140).map(|at| (at, 0)).collect();
    let mut guest = Guest::sole(&mut memory);
    guest.write(Va::new(0x100), &0x110_u64.to_le_bytes()).expect("mapped");
    guest.write(Va::new(0x128), &0x4000_u64.to_le_bytes()).expect("mapped");
    let listener = InterfaceAt::from_slot(0x100, Word::Wide).expect("low address");
    let invoke = delivery(&mut guest, Notification { listener, data: vec![1], due: kome::Instant::ZERO }).expect("readable");
    assert_eq!(invoke.target, 0x4000);
}
