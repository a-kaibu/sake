//! 装置の方法の性質。

use sake_ordered::BTreeMap;

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};

use super::{Devices, compact, get_caps, get_speaker_config, initialize, names_device, ready_device, set_cooperative_level, set_speaker_config, verify_certification};
use crate::object::{Kind, Object, Stage, Version};
use crate::result::{DS_OK, DSERR_ALREADYINITIALIZED, DSERR_NODRIVER, DSERR_UNINITIALIZED, E_INVALIDARG};
use crate::state::Device;

/// 装置。
const DEVICE: u32 = 0x30;
/// その IUnknown の facade。
const FACADE: u32 = 0x40;
/// 出力先。
const OUT: u32 = 0x1000;

fn objects(stage: Stage) -> BTreeMap<u32, Object> {
    let device = Device { version: Version::Seven, stage, coop_level: 0, coop_hwnd: 0, primary_kept: None };
    let mut objects = BTreeMap::new();
    objects.insert(DEVICE, Object { refs: 1, kind: Kind::Device(device) });
    objects.insert(FACADE, Object { refs: 1, kind: Kind::DeviceUnknown { device: DEVICE, holds: false } });
    objects
}

fn memory() -> BTreeMap<u32, u8> {
    (OUT..).take(128).map(|at| (at, 0xCC)).collect()
}

fn view<'a>(memory: &'a mut BTreeMap<u32, u8>, objects: &'a mut BTreeMap<u32, Object>) -> Devices<'a> {
    Devices { guest: Guest::sole(memory), objects }
}

proptest! {
    #[test]
    fn prop_a_fresh_device_refuses_until_initialized(through in any::<bool>()) {
        let this = if through { FACADE } else { DEVICE };
        let mut all = objects(Stage::Fresh);
        let mut memory = memory();
        prop_assert_eq!(ready_device(&mut all, this), Ok(Err(DSERR_UNINITIALIZED)));
        prop_assert_eq!(compact(view(&mut memory, &mut all), (ComObject(this),)).unwrap().value, DSERR_UNINITIALIZED);
        let first = initialize(view(&mut memory, &mut all), (ComObject(this), Va::new(0))).unwrap();
        prop_assert_eq!((first.value, first.error), (DS_OK, Some(WinError::SUCCESS)));
        let second = initialize(view(&mut memory, &mut all), (ComObject(this), Va::new(0))).unwrap();
        prop_assert_eq!((second.value, second.error), (DSERR_ALREADYINITIALIZED, None));
        prop_assert_eq!(ready_device(&mut all, this), Ok(Ok(DEVICE)));
        prop_assert_eq!(compact(view(&mut memory, &mut all), (ComObject(this),)).unwrap().value, DS_OK);
    }

    #[test]
    fn prop_initialize_needs_a_playing_device(guid in any::<[u8; 16]>()) {
        let mut all = objects(Stage::Fresh);
        let mut memory = memory();
        Guest::sole(&mut memory).write(Va::new(OUT), &guid).unwrap();
        let plays = crate::endpoint::plays(guid);
        prop_assert_eq!(names_device(&mut Guest::sole(&mut memory), Va::new(OUT)), Ok(plays));
        let answer = initialize(view(&mut memory, &mut all), (ComObject(DEVICE), Va::new(OUT))).unwrap();
        prop_assert_eq!(answer.value, if plays { DS_OK } else { DSERR_NODRIVER });
    }

    #[test]
    fn prop_the_cooperative_level_is_remembered(hwnd in 0_u32..3, level in 0_u32..7) {
        let mut all = objects(Stage::Ready);
        let mut memory = memory();
        let answer = set_cooperative_level(view(&mut memory, &mut all), (ComObject(FACADE), Hwnd(hwnd), Number(level))).unwrap();
        let accepted = hwnd != 0 && (1..=4).contains(&level);
        prop_assert_eq!(answer.value, if accepted { DS_OK } else { E_INVALIDARG });
        let Some(Kind::Device(device)) = all.get(&DEVICE).map(|object| &object.kind) else { return Err(TestCaseError::fail("装置")) };
        prop_assert_eq!((device.coop_level, device.coop_hwnd), if accepted { (level, hwnd) } else { (0, 0) });
    }

    #[test]
    fn prop_the_device_reports_its_caps(size in (0_u32..0x200).prop_filter("DSCAPS の大きさでない", |size| *size != 0x60)) {
        let mut all = objects(Stage::Ready);
        let mut memory = memory();
        Guest::sole(&mut memory).write_words(Va::new(OUT), &[size]).unwrap();
        prop_assert_eq!(get_caps(view(&mut memory, &mut all), (ComObject(DEVICE), Va::new(OUT))).unwrap().value, E_INVALIDARG);
        Guest::sole(&mut memory).write_words(Va::new(OUT), &[0x60]).unwrap();
        prop_assert_eq!(get_caps(view(&mut memory, &mut all), (ComObject(DEVICE), Va::new(OUT))).unwrap().value, DS_OK);
        let words: [u32; 5] = Guest::sole(&mut memory).words(Va::new(OUT)).unwrap();
        prop_assert_eq!(words, [0x60, 0xf1f, 100, 200_000, 0]);
    }

    #[test]
    fn prop_certification_and_speakers_are_reported(value in prop_oneof![any::<u32>(), 0..12u32, (0..200u32, 0..12u32).prop_map(|(angle, config)| angle << 16 | config)]) {
        let mut all = objects(Stage::Ready);
        let mut memory = memory();
        prop_assert_eq!(verify_certification(view(&mut memory, &mut all), (ComObject(DEVICE), Va::new(OUT))).unwrap().value, DS_OK);
        let [certified]: [u32; 1] = Guest::sole(&mut memory).words(Va::new(OUT)).unwrap();
        prop_assert_eq!(certified, 1);
        let speakers = get_speaker_config(view(&mut memory, &mut all), (ComObject(DEVICE), Va::new(OUT))).unwrap();
        prop_assert_eq!((speakers.value, speakers.error), (DS_OK, Some(WinError::SXS_KEY_NOT_FOUND)));
        let [config]: [u32; 1] = Guest::sole(&mut memory).words(Va::new(OUT)).unwrap();
        prop_assert_eq!(config, 0x0014_0004);
        let set = set_speaker_config(view(&mut memory, &mut all), (ComObject(DEVICE), Number(value))).unwrap();
        let taken = value <= 9 || (value & 0xffff == 4 && (5..=180).contains(&(value >> 16)));
        prop_assert_eq!(set.value, if taken { DS_OK } else { E_INVALIDARG });
    }
}
