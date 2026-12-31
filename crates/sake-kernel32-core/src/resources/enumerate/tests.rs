//! 資源の列挙を偽のイメージとメモリで呼ぶ。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_pe::{Data, Key, Resources};
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Callbacks, Enumeration, Listed, Passed, languages, names, types};
use crate::codepage::CodePage;
use crate::resources::calls::{Images, Modules};
use crate::testing::Bytes;

struct State {
    memory: Bytes,
    resources: Resources,
}

impl Images for State {
    fn image_base(&self) -> u32 {
        0x40_0000
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn resources_of(&self, module: u32) -> Option<Option<&Resources>> {
        (module == 0x40_0000).then_some(Some(&self.resources))
    }
}

impl Modules for State {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }
}

/// 種類 10 の名前 `name` (言語 `language`) の資源が一つあるイメージ。
fn state(name: Key, language: u16) -> State {
    let data = Data { entry: 0, rva: 0, size: 0, language };
    let resources = Resources::of(std::iter::once(((Key::Id(10), name), vec![data])).collect());
    State { memory: Bytes::default(), resources }
}

const fn asked(width: Encoding, module: u32) -> Enumeration {
    Enumeration { width, module: Hinstance(module), proc: Va::new(0x1234), param: 9 }
}

fn calls(listed: Result<Listed, Halt>) -> Vec<Vec<Passed>> {
    let Ok(Listed::Callbacks(Callbacks { calls, .. })) = listed else { panic!("呼び返さない") };
    calls
}

proptest! {
    #[test]
    fn each_call_carries_the_module_and_the_parameter(name in "[A-Z]{1,8}", language in any::<u16>()) {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut state = state(Key::Name(units.clone()), language);
        let listed = calls(names(&mut state, asked(Encoding::Ansi, 0), Va::new(10)));
        let mut bytes = name.into_bytes();
        bytes.push(0);
        prop_assert_eq!(listed, vec![vec![Passed::Value(0), Passed::Value(10), Passed::Bytes(bytes), Passed::Value(9)]]);
        let wide = calls(names(&mut state, asked(Encoding::Wide, 0), Va::new(10)));
        let expected: Vec<u8> = units.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect();
        prop_assert_eq!(wide[0].get(2), Some(&Passed::Bytes(expected)));
    }

    #[test]
    fn languages_are_listed_and_missing_keys_answer(language in any::<u16>(), missing in 11_u32..100) {
        let mut state = state(Key::Id(7), language);
        let kinds = calls(types(&mut state, asked(Encoding::Wide, 0)));
        prop_assert_eq!(kinds, vec![vec![Passed::Value(0), Passed::Value(10), Passed::Value(9)]]);
        let listed = calls(languages(&mut state, asked(Encoding::Ansi, 0), (Va::new(10), Va::new(7))));
        prop_assert_eq!(listed[0].get(3), Some(&Passed::Value(u32::from(language))));
        let none = names(&mut state, asked(Encoding::Ansi, 0), Va::new(missing));
        prop_assert_eq!(none, Ok(Listed::Answer(Answer::fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0))));
    }

    #[test]
    fn an_unknown_module_is_refused(module in 1_u32..0x1000) {
        let mut state = state(Key::Id(7), 0);
        let listed = types(&mut state, asked(Encoding::Ansi, module));
        prop_assert!(matches!(listed, Err(Halt::Refused(_))));
    }
}
