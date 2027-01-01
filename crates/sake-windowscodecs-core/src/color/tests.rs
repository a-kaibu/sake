use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, Operation, Step};

use super::*;
use crate::testing::{bytes, word};

const THIS: ComObject = ComObject(0x1000);
const DATA: u32 = 0x4000;
const ROOM: u32 = 0x5000;
const ACTUAL: u32 = 0x6000;

struct One(ColorContext);

impl Colors for One {
    fn color(&self, at: u32) -> Option<&ColorContext> {
        (at == THIS.0).then_some(&self.0)
    }

    fn color_mut(&mut self, at: u32) -> Option<&mut ColorContext> {
        (at == THIS.0).then_some(&mut self.0)
    }
}

/// 三種類の中身。
fn contents() -> impl Strategy<Value = ColorContext> {
    prop_oneof![
        Just(ColorContext::Empty),
        any::<u32>().prop_map(ColorContext::Exif),
        proptest::collection::vec(any::<u8>(), 0..8).prop_map(|profile| ColorContext::Profile(profile.into())),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// Exif を持つ物はプロファイルにならず、プロファイルを持つ物は Exif にならない。断ったら中身は変わらない。
    #[test]
    fn a_context_keeps_its_kind(before in contents(), space in any::<u32>()) {
        let named = matches!(before, ColorContext::Exif(_));
        let loaded = matches!(before, ColorContext::Profile(_));
        let mut held = before.clone();
        prop_assert_eq!(held.load(vec![7].into()), if named { Err(Refusal::WrongState) } else { Ok(()) });
        prop_assert_eq!(held, if named { before.clone() } else { ColorContext::Profile(vec![7].into()) });
        let mut held = before.clone();
        prop_assert_eq!(held.name(space), if loaded { Err(Refusal::WrongState) } else { Ok(()) });
        prop_assert_eq!(held, if loaded { before.clone() } else { ColorContext::Exif(space) });
        let mut held = before.clone();
        prop_assert_eq!(held.clear(), if named { Err(Refusal::WrongState) } else { Ok(()) });
        prop_assert_eq!(held, if named { before } else { ColorContext::Empty });
    }

    /// 持たせたプロファイルは、足りる置き場へそのまま出る。足りなければ長さだけを書く。
    #[test]
    fn a_profile_comes_back(profile in proptest::collection::vec(any::<u8>(), 1..8), room in 0_u32..10) {
        let len = u32::try_from(profile.len()).unwrap();
        let mut memory: BTreeMap<u32, u8> = (DATA..).zip(profile.iter().copied()).collect();
        memory.extend((ROOM..ROOM + 16).map(|at| (at, 0xcc)));
        memory.extend((ACTUAL..ACTUAL + 4).map(|at| (at, 0xcc)));
        let mut one = One(ColorContext::Empty);
        let loaded = initialize_from_memory(State { colors: &mut one, guest: Guest::sole(&mut memory) }, (THIS, Va::new(DATA), DataLength(len)));
        prop_assert_eq!(loaded.map(|answer| answer.value), Ok(0));
        let got = get_profile_bytes(State { colors: &mut one, guest: Guest::sole(&mut memory) }, (THIS, DataLength(room), Va::new(ROOM), Va::new(ACTUAL)));
        prop_assert_eq!(got.map(|answer| answer.value), Ok(if room < len { 0x8898_2f8c } else { 0 }));
        prop_assert_eq!(word(&memory, ACTUAL), len);
        let copied = bytes(&memory, ROOM, len);
        prop_assert_eq!(copied, if room < len { vec![0xcc; profile.len()] } else { profile });
    }

    /// 名前のある呼び出しだけがファイルを頼み、空にしてから頼む。頼みに答えは届かない。
    #[test]
    fn a_file_is_asked_for_by_name(before in contents(), name in prop_oneof![Just(0_u32), Just(DATA)]) {
        let named = matches!(before, ColorContext::Exif(_));
        let mut one = One(before.clone());
        let mut memory = BTreeMap::new();
        let step = InitializeFromFilename::start(State { colors: &mut one, guest: Guest::sole(&mut memory) }, (THIS, Va::new(name)));
        match step {
            Ok(Step::Ask(asked, Opening)) => {
                prop_assert!(name != 0 && !named);
                prop_assert_eq!(asked, Open { this: THIS.0, name: Va::new(name) });
                prop_assert_eq!(&one.0, &ColorContext::Empty);
                let stuck = InitializeFromFilename::resume(State { colors: &mut one, guest: Guest::sole(&mut memory) }, Opening, ());
                prop_assert!(matches!(stuck, Err(Halt::Broken(_))));
            }
            Ok(Step::Done(answer)) => {
                prop_assert_eq!(answer.value, if name == 0 { 0x8007_0057 } else { 0x8898_2f04 });
                prop_assert_eq!(&one.0, &before);
            }
            Err(halt) => prop_assert!(false, "{halt:?}"),
        }
    }

    /// Exif の番号を持つ物だけがその番号を答え、他は 0xffffffff。
    #[test]
    fn a_context_tells_its_space(before in contents()) {
        let mut memory: BTreeMap<u32, u8> = (ACTUAL..ACTUAL + 4).map(|at| (at, 0)).collect();
        let mut one = One(before.clone());
        let told = get_exif_color_space(State { colors: &mut one, guest: Guest::sole(&mut memory) }, (THIS, Va::new(ACTUAL)));
        prop_assert_eq!(told.map(|answer| answer.value), Ok(0));
        prop_assert_eq!(word(&memory, ACTUAL), if let ColorContext::Exif(space) = before { space } else { u32::MAX });
    }
}
