//! ファイルと資源からのテクスチャの性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Hinstance};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Operation, Step};

use super::*;
use crate::calls::outside::{Ansi, INVALIDCALL, INVALIDDATA, Text, Unopened};

const DEVICE: u32 = 0x100;
const METHODS: u32 = 0x200;
const CODE: u32 = 0xA000;

fn world() -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (DEVICE..).zip(METHODS.to_le_bytes()).collect();
    for number in 0..32u32 {
        let at = METHODS.saturating_add(number.saturating_mul(4));
        memory.extend((at..).zip(CODE.saturating_add(number).to_le_bytes()));
    }
    memory
}

fn math(memory: &mut BTreeMap<u32, u8>) -> Math<'_> {
    Math { guest: Guest::sole(memory), cpu: None }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// Ex でない版は Ex の装置かを聞き、そうでなければ画像の出所を読む。
    #[test]
    fn a_file_is_read_before_the_texture_is_made(path in 1u32.., out in 1u32..) {
        let mut memory = world();
        let none = TextureFromFile::<Ansi>::start(math(&mut memory), (ComObject(0), Va::new(path), Va::new(out)));
        prop_assert!(matches!(none, Ok(Step::Done(answer)) if answer == Answer::new(INVALIDCALL)));
        let asked = TextureFromFile::<Ansi>::start(math(&mut memory), (ComObject(DEVICE), Va::new(path), Va::new(out)));
        let Ok(Step::Ask(Need::Call(invoke), next)) = asked else { return Err(TestCaseError::fail("装置に聞かない")) };
        prop_assert_eq!(invoke.target, CODE);
        prop_assert_eq!(invoke.args.first(), Some(&Argument::Value(DEVICE)));
        let not_extended = Returned { value: 0x8000_4002, blocks: Vec::new() };
        let read = TextureFromFile::<Ansi>::resume(math(&mut memory), next, not_extended.clone());
        let Ok(Step::Ask(Need::Read(text), next)) = read else { return Err(TestCaseError::fail("読み込みを頼まない")) };
        prop_assert_eq!(text, Text::Ansi(Va::new(path)));
        let missing = Returned { value: Unopened::Missing.code(), blocks: Vec::new() };
        let failed = TextureFromFile::<Ansi>::resume(math(&mut memory), next.clone(), missing);
        prop_assert!(matches!(failed, Ok(Step::Done(answer)) if answer == Unopened::Missing.answer()));
        let junk = Returned { value: 0, blocks: vec![vec![1, 2, 3, 4]] };
        let broken = TextureFromFile::<Ansi>::resume(math(&mut memory), next, junk);
        prop_assert!(matches!(broken, Ok(Step::Done(answer)) if answer == Answer::new(INVALIDDATA)));

        let asked = TextureFromResource::<Ansi>::start(math(&mut memory), (ComObject(DEVICE), Hinstance(0), Va::new(path), Va::new(out)));
        let Ok(Step::Ask(_, next)) = asked else { return Err(TestCaseError::fail("装置に聞かない")) };
        let looked = TextureFromResource::<Ansi>::resume(math(&mut memory), next, not_extended);
        let Ok(Step::Ask(Need::Resource { .. }, next)) = looked else { return Err(TestCaseError::fail("資源を引かない")) };
        let none = TextureFromResource::<Ansi>::resume(math(&mut memory), next, Returned { value: 0, blocks: Vec::new() });
        prop_assert!(matches!(none, Ok(Step::Done(answer)) if answer == Answer::new(INVALIDDATA)));
    }
}
