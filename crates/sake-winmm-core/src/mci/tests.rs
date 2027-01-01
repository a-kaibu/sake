//! MCI の名前と装置の番号。

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{ALL_DEVICES, DEVICE_TYPES, DeviceNames, MciCase, Naming, is_wave_name, known_type, mci_get_device_id_a, mci_get_device_id_w};
use crate::testing::Window;

/// 一つの装置だけを持つ表。
struct One {
    name: String,
    id: u32,
    owner: ThreadId,
}

impl DeviceNames for One {
    fn device_named(&self, name: &str) -> Option<(u32, ThreadId)> {
        name.eq_ignore_ascii_case(&self.name).then_some((self.id, self.owner))
    }
}

/// 番号 `number` のスレッド。
fn thread(number: u32) -> ThreadId {
    ThreadId::saved(number, core::num::NonZeroU32::MIN, InstanceId::new(1))
}

/// 名前 `name` を入れたメモリに、`encoding` の形の呼び出しをする。
fn asked(devices: &One, caller: ThreadId, encoding: Encoding, name: &str) -> Result<Answer, Halt> {
    let mut memory = Window::default();
    let ended = format!("{name}\0");
    let bytes = if encoding == Encoding::Wide { ended.encode_utf16().flat_map(u16::to_le_bytes).collect() } else { ended.into_bytes() };
    let at = Va::new(Window::BASE);
    Guest::sole(&mut memory).write(at, &bytes).expect("名前を書く");
    let view = Naming { guest: Guest::sole(&mut memory), devices, thread: caller, code_page: CodePage::Western };
    match encoding {
        Encoding::Ansi => mci_get_device_id_a(view, (at,)),
        Encoding::Wide => mci_get_device_id_w(view, (at,)),
    }
}

/// `name` の各文字の大小を `upper` の並びで変える。
fn cased(name: &str, upper: &[bool]) -> String {
    name.chars().zip(upper.iter().cycle()).map(|(letter, up)| if *up { letter.to_ascii_uppercase() } else { letter }).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn prop_device_types_are_known_in_any_case(index in 0..DEVICE_TYPES.len(), upper in proptest::collection::vec(any::<bool>(), 1..6), other in "[g-hj-kq]{1,6}") {
        let name = DEVICE_TYPES.get(index).map_or_else(String::new, |kind| cased(kind, &upper));
        prop_assert!(known_type(&name));
        prop_assert!(known_type(""));
        let unknown = known_type(&other);
        prop_assert!(!unknown);
    }

    #[test]
    fn prop_wave_names_end_with_the_extension(stem in "[a-z]{1,8}", upper in proptest::collection::vec(any::<bool>(), 1..4)) {
        let wave = is_wave_name(&format!("dir\\{stem}.{}", cased("wav", &upper)));
        prop_assert!(wave);
        let plain = is_wave_name(&stem);
        let longer = is_wave_name(&format!("{stem}.wave"));
        prop_assert!(!plain && !longer);
    }

    #[test]
    fn prop_command_text_is_read_in_both_forms(name in "[a-z]{1,8}", wide: bool) {
        let owner = thread(1);
        let devices = One { name: name.clone(), id: 3, owner };
        let encoding = if wide { Encoding::Wide } else { Encoding::Ansi };
        prop_assert_eq!(asked(&devices, owner, encoding, &name), Ok(Answer::new(3)));
        let long = "a".repeat(260);
        prop_assert_eq!(asked(&devices, owner, encoding, &long), Err(Halt::Refused(MciCase::NameOverMaxPath.into())));
    }

    #[test]
    fn prop_a_device_is_found_by_its_owner(id in 1_u32..50, upper in proptest::collection::vec(any::<bool>(), 1..6), wide: bool) {
        let owner = thread(1);
        let devices = One { name: String::from("bgm"), id, owner };
        let encoding = if wide { Encoding::Wide } else { Encoding::Ansi };
        prop_assert_eq!(asked(&devices, owner, encoding, &cased("bgm", &upper)), Ok(Answer::new(id)));
        prop_assert_eq!(asked(&devices, owner, encoding, &cased("all", &upper)), Ok(Answer::new(ALL_DEVICES)));
        prop_assert_eq!(asked(&devices, owner, encoding, "se"), Ok(Answer::new(0)));
        prop_assert_eq!(asked(&devices, owner, encoding, "vcr"), Err(Halt::Refused(MciCase::DeviceTypeOrEmptyName.into())));
        prop_assert_eq!(asked(&devices, thread(2), encoding, "bgm"), Err(Halt::Refused(MciCase::MciOfOtherThread.into())));
    }
}
