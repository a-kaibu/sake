use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_winapi::args::GlEnum;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Operation, Step};

use super::{GetProcAddress, GetString, ProcAddress, TextAddress};
use crate::driver::Driver;
use crate::driver::calls::Wgl;
use crate::driver::tests::{thread, window};
use crate::held::ContextHandle;
use crate::query::GlString;

fn wgl<'a>(driver: &'a mut Driver, memory: &'a mut BTreeMap<u32, u8>) -> Wgl<'a> {
    Wgl { driver, thread: thread(1), exact: false, loaded: true, guest: Guest::sole(memory) }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    /// 名前は読んだまま尋ね、番地が無ければ失敗の答え。文脈の無い wglGetProcAddress は名前を読まない。
    #[test]
    fn a_name_is_asked_as_read(name in "[a-zA-Z]{1,40}", address in any::<Option<u32>>()) {
        let (mut driver, mut memory) = (Driver::default(), (0x100..0x200).map(|at| (at, 0)).collect::<BTreeMap<u32, u8>>());
        memory.extend((0x100..).zip(name.bytes()));
        let at = Va::new(0x100);
        let Ok(Step::Done(refused)) = GetProcAddress::<true>::start(wgl(&mut driver, &mut memory), (Va::new(1),)) else { panic!("文脈が無い") };
        prop_assert!(refused.value == 0 && refused.error.is_some());
        let Ok(Step::Ask(asked, ())) = GetProcAddress::<false>::start(wgl(&mut driver, &mut memory), (at,)) else { panic!("尋ねる") };
        prop_assert_eq!(asked, ProcAddress(name.into_bytes()));
        let Ok(Step::Done(answer)) = GetProcAddress::<false>::resume(wgl(&mut driver, &mut memory), (), address) else { panic!("答える") };
        prop_assert_eq!(answer.value, address.unwrap_or(0));
        prop_assert_eq!(answer.error.is_some(), address.is_none());
        let Ok(Step::Done(again)) = GetProcAddress::<true>::resume(wgl(&mut driver, &mut memory), (), address) else { panic!("答える") };
        prop_assert_eq!(again.value, answer.value);
    }

    /// 今の文脈があれば、知っている名前の文字列の番地を尋ね、知らない名前は 0。
    #[test]
    fn a_known_string_is_asked(name in prop_oneof![0x1f00_u32..0x1f04, any::<u32>()], at in any::<u32>()) {
        let (mut driver, mut memory) = (Driver::default(), BTreeMap::new());
        let aim = window((4, 4));
        driver.set(aim, 1).unwrap();
        let context = ContextHandle(driver.create(aim).unwrap().value);
        driver.make_current(thread(1), Hgdi(5), aim, context).unwrap();
        match GetString::start(wgl(&mut driver, &mut memory), (GlEnum(name),)).unwrap() {
            Step::Ask(TextAddress(text), ()) => prop_assert_eq!(GlString::new(name), Some(text)),
            Step::Done(answer) => prop_assert!(answer.value == 0 && GlString::new(name).is_none()),
        }
        let Ok(Step::Done(answer)) = GetString::resume(wgl(&mut driver, &mut memory), (), Va::new(at)) else { panic!("答える") };
        prop_assert_eq!(answer.value, at);
    }
}
