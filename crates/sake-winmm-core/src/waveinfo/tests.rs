//! waveOut の装置の関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, MessageNumber, Number, WaveOut};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Operation, Step};

use super::{Opening, SetVolume, Waving, wave_out_get_dev_caps_a, wave_out_get_dev_caps_w, wave_out_get_id, wave_out_get_volume, wave_out_message};
use crate::testing::Window;
use crate::volume::{Loudness, Volume};
use crate::wave::open::Route;

/// 試験の装置。閉じていれば先が無い。
struct Wave(Option<Route>);

impl Opening for Wave {
    fn route(&self) -> Option<Route> {
        self.0
    }
}

/// 開いている HWAVEOUT と閉じた HWAVEOUT。
const OPEN: u32 = 0x100;
const CLOSED: u32 = 0x102;

#[derive(Default)]
struct Setup {
    window: Window,
    waves: BTreeMap<u32, Wave>,
    loudness: Loudness,
}

impl Setup {
    fn opened(route: Route) -> Self {
        let mut setup = Self::default();
        setup.waves.insert(OPEN, Wave(Some(route)));
        setup.waves.insert(CLOSED, Wave(None));
        setup
    }

    fn view(&mut self) -> Waving<'_, Wave> {
        Waving { guest: Guest::sole(&mut self.window), waves: &self.waves, speakers: true, loudness: &mut self.loudness, notifies: false }
    }
}

fn routes() -> impl Strategy<Value = Route> {
    prop_oneof![Just(Route::Device), Just(Route::Mapper)]
}

proptest! {
    /// 番号は HWAVEOUT だけが答え、閉じた HWAVEOUT と知らない値は装置でない。
    #[test]
    fn prop_ids_and_handles_name_devices(route in routes(), word in prop_oneof![Just(OPEN), Just(CLOSED), Just(0_u32), Just(u32::MAX), 1_u32..64]) {
        let mut setup = Setup::opened(route);
        let answer = wave_out_get_id(setup.view(), (WaveOut(word), Va::new(Window::BASE))).unwrap();
        prop_assert_eq!(answer.value, if word == OPEN { 0 } else { 5 });
        let expected: Vec<u8> = if word == OPEN { route.id().to_le_bytes().to_vec() } else { Vec::new() };
        prop_assert_eq!(setup.window.written(), expected);
        let none = wave_out_get_id(setup.view(), (WaveOut(word), Va::new(0))).unwrap();
        prop_assert_eq!(none.value, 11);
    }

    /// 決めた音量は、ホストへ渡る大きさと読み返す語の両方になる。
    #[test]
    fn prop_volume_is_read_back(level: u32, device in prop_oneof![Just(OPEN), Just(0_u32), Just(u32::MAX)]) {
        let mut setup = Setup::opened(Route::Device);
        let step = SetVolume::<Wave>::start(setup.view(), (WaveOut(device), Number(level))).unwrap();
        match step {
            Step::Ask(louder, answer) => {
                prop_assert_eq!(louder.0, Volume::of(level));
                prop_assert_eq!(SetVolume::<Wave>::resume(setup.view(), answer, ()).unwrap(), Step::Done(answer));
            }
            Step::Done(answer) => {
                prop_assert_eq!(level, u32::MAX);
                prop_assert_eq!(answer.value, 0);
            }
        }
        let answer = wave_out_get_volume(setup.view(), (WaveOut(device), Va::new(Window::BASE))).unwrap();
        prop_assert_eq!(answer.value, 0);
        prop_assert_eq!(answer.error, None);
        prop_assert_eq!(setup.window.written(), level.to_le_bytes().to_vec());
    }

    /// 説明は求めた大きさだけを写し、最後のエラーは開いている装置の有無で決まる。
    #[test]
    fn prop_caps_are_copied_to_the_asked_size(size in 1_u32..=52, wide: bool, open: bool, mapper: bool) {
        let mut setup = if open { Setup::opened(Route::Device) } else { Setup::default() };
        let device = SizeT(u64::from(if mapper { u32::MAX } else { 0 }));
        let args = (device, Va::new(Window::BASE), DataLength(if wide { 84 } else { size }));
        let answer = if wide { wave_out_get_dev_caps_w(setup.view(), args) } else { wave_out_get_dev_caps_a(setup.view(), args) }.unwrap();
        prop_assert_eq!(answer.value, 0);
        prop_assert_eq!(answer.error, Some(if open { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS }));
        prop_assert_eq!(setup.window.written().len(), if wide { 84 } else { usize::try_from(size).unwrap() });
        if wide && !mapper {
            let short = wave_out_get_dev_caps_w(setup.view(), (device, Va::new(Window::BASE), DataLength(size))).unwrap();
            prop_assert_eq!(short.value, 11);
            prop_assert_eq!(&setup.window.written()[80..84], &[0x2E, 0, 0, 0]);
        }
    }

    /// 測ったメッセージだけが答え、測っていないメッセージは拒む。
    #[test]
    fn prop_only_measured_messages_are_answered(message in prop_oneof![Just(3_u32), Just(4), Just(0x10), Just(0x80D), 0x100_u32..0x800], handle: bool) {
        let mut setup = Setup::opened(Route::Device);
        let device = if handle { OPEN } else { 0 };
        let args = (WaveOut(device), MessageNumber(message), SizeT(u64::from(Window::BASE)), SizeT(0));
        let answered = wave_out_message(setup.view(), args).map(|answer| answer.value);
        let expected = match message {
            3 => Some(0x6_0000),
            4 => Some(6),
            0x10 => Some(if handle { 0 } else { 6 }),
            0x80D => Some(if handle { 8 } else { 0 }),
            _ => None,
        };
        prop_assert_eq!(answered.ok(), expected);
    }
}
