//! 資源の列挙を偽のイメージとメモリで呼ぶ。

use crate::resources::calls::NotModule;
use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_pe::{Data, Key, Resources};
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Enumeration, Listed, languages, names, types};
use super::calls::{EnumResourceLanguages, EnumResourceTypes};
use sake_winapi::args::Ansi;
use sake_winapi::invoke::{Argument, Guarded, Returned};
use sake_winapi::step::{Operation, Step};
use crate::callbacks::{List, Lists};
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

    fn resources_of(&self, module: u32) -> Result<Option<&Resources>, NotModule> {
        if module == 0x40_0000 { Ok(Some(&self.resources)) } else { Err(NotModule) }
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

fn calls(listed: Result<Listed, Halt>) -> Vec<Vec<Argument>> {
    let Ok(Ok(callbacks)) = listed else { panic!("呼び返さない") };
    let mut step = callbacks.next(core::convert::identity, Answer::new(1));
    let mut seen = Vec::new();
    while let Step::Ask(invoke, next) = step {
        assert_eq!(invoke.target, 0x1234);
        seen.push(invoke.args);
        step = next.next(core::convert::identity, Answer::new(1));
    }
    seen
}

/// 呼び返しが `value` を返したときの、`O` の一つだけの資源の列挙の答え。
fn answer_to<L: for<'a> List<State<'a> = &'a mut dyn Modules, Ask = Guarded>>(args: L::Args, value: u32) -> Result<Answer, Halt> {
    let mut state = state(Key::Id(7), 0x409);
    let Step::Ask(_, next) = Lists::<L>::start(&mut state, args)? else { panic!("呼び返さない") };
    let Step::Done(answer) = Lists::<L>::resume(&mut state, next, Returned { value, blocks: Vec::new() })? else { panic!("資源は一つ") };
    Ok(answer)
}


proptest! {
    #[test]
    fn each_call_carries_the_module_and_the_parameter(name in "[A-Z]{1,8}", language in any::<u16>()) {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut state = state(Key::Name(units.clone()), language);
        let listed = calls(names(&mut state, asked(Encoding::Ansi, 0), Va::new(10)));
        let mut bytes = name.into_bytes();
        bytes.push(0);
        prop_assert_eq!(listed, vec![vec![Argument::Value(0), Argument::Value(10), Argument::Block(bytes), Argument::Value(9)]]);
        let wide = calls(names(&mut state, asked(Encoding::Wide, 0), Va::new(10)));
        let expected: Vec<u8> = units.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect();
        prop_assert_eq!(wide[0].get(2), Some(&Argument::Block(expected)));
    }

    #[test]
    fn languages_are_listed_and_missing_keys_answer(language in any::<u16>(), missing in 11_u32..100) {
        let mut state = state(Key::Id(7), language);
        let kinds = calls(types(&state, asked(Encoding::Wide, 0)));
        prop_assert_eq!(kinds, vec![vec![Argument::Value(0), Argument::Value(10), Argument::Value(9)]]);
        let listed = calls(languages(&mut state, asked(Encoding::Ansi, 0), (Va::new(10), Va::new(7))));
        prop_assert_eq!(listed[0].get(3), Some(&Argument::Value(u32::from(language))));
        let none = names(&mut state, asked(Encoding::Ansi, 0), Va::new(missing));
        prop_assert_eq!(none, Ok(Err(Answer::fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0))));
    }

    #[test]
    fn an_unknown_module_is_refused(module in 1_u32..0x1000) {
        let state = state(Key::Id(7), 0);
        let listed = types(&state, asked(Encoding::Ansi, module));
        prop_assert!(matches!(listed, Err(Halt::Refused(_))));
    }

    /// 0 が返れば FALSE と ERROR_RESOURCE_ENUM_USER_STOP。尽きれば TRUE で、言語の列挙だけが最後のエラーを 0 にする。
    #[test]
    fn a_zero_stops_the_listing(value in 1_u32..) {
        let proc = Va::new(0x1234);
        let kinds = (Hinstance(0), proc, Va::new(9));
        let spoken = (Hinstance(0), Va::new(10), Va::new(7), proc, Va::new(9));
        let stopped = Answer::fail(WinError::RESOURCE_ENUM_USER_STOP, 0);
        prop_assert_eq!(answer_to::<EnumResourceTypes<Ansi>>(kinds, 0)?, stopped);
        prop_assert_eq!(answer_to::<EnumResourceLanguages<Ansi>>(spoken, 0)?, stopped);
        prop_assert_eq!(answer_to::<EnumResourceTypes<Ansi>>(kinds, value)?, Answer::new(1));
        prop_assert_eq!(answer_to::<EnumResourceLanguages<Ansi>>(spoken, value)?, Answer::fail(WinError::SUCCESS, 1));
    }
}
