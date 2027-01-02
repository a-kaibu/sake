use proptest::prelude::*;
use sake_winapi::encoding::Encoding;

use super::message::{reset, short};
use super::{Notify, Port, Ports, Route, caps};

#[test]
fn a_handle_names_only_the_open_port() {
    let port = Port { handle: 5, route: Route::Device, notify: Notify::Nothing, running: None };
    let ports = Ports { open: Some(port), ..Ports::default() };
    assert_eq!(ports.port(5).map(|port| port.handle), Some(5));
    assert!(ports.port(6).is_none());
}

#[test]
fn the_synth_keeps_one_level() {
    let mut ports = Ports::default();
    assert_eq!(ports.volume(Route::Device), u32::MAX);
    assert_eq!(ports.set_volume(Route::Device, 0x8000_4000), 0x4000_4000);
    assert_eq!(ports.set_volume(Route::Mapper, 0x8000_4000), 0x8000_4000);
    assert_eq!((ports.volume(Route::Device), ports.volume(Route::Mapper)), (0x4000_4000, 0x8000_4000));
}

#[test]
fn a_data_byte_repeats_the_last_status() {
    let mut running = None;
    assert_eq!(short(0x403C, &mut running), Vec::<u8>::new());
    assert_eq!(short(0x0040_3C90, &mut running), vec![0x90, 0x3C, 0x40]);
    assert_eq!(short(0x403C, &mut running), vec![0x90, 0x3C, 0x40]);
    assert_eq!(short(0xF8, &mut running), vec![0xF8]);
    assert_eq!(running, Some(0x90));
    assert_eq!(short(0xF6, &mut running), vec![0xF6]);
    assert_eq!(running, None);
}

#[test]
fn reset_silences_every_channel() {
    assert_eq!(reset().len(), 32);
}

#[test]
fn the_caps_have_the_size_of_their_form() {
    assert_eq!(caps::bytes(Route::Device, Encoding::Ansi).len(), 100);
    assert_eq!(caps::bytes(Route::Mapper, Encoding::Wide).len(), 132);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn prop_a_set_level_is_the_level_kept(level: u32, synth: bool, handle in 1_u32..10) {
        let route = if synth { Route::Device } else { Route::Mapper };
        let mut ports = Ports { open: Some(Port { handle, route, notify: Notify::Nothing, running: None }), ..Ports::default() };
        let kept = ports.set_volume(route, level);
        prop_assert_eq!(ports.volume(route), kept);
        prop_assert_eq!(kept & 0xFFFF, level & 0xFFFF);
        prop_assert!(ports.port(handle).is_some());
        prop_assert!(ports.port(handle.wrapping_add(1)).is_none());
    }

    #[test]
    fn prop_the_message_starts_with_a_status(words in proptest::collection::vec(any::<u32>(), 1..8)) {
        let mut running = None;
        for word in words {
            let bytes = short(word, &mut running);
            prop_assert!(bytes.first().is_none_or(|&status| status >= 0x80));
            prop_assert!(bytes.len() <= 3);
        }
    }
}
