//! 状態を作る方法の性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;

use super::super::testing::{OUT, THIS, a_device, memory, table, words as written};
use super::*;

/// 説明の語の番地。
const DESC: u32 = 0x4000;

fn device_table() -> Objects<Kind> {
    table(a_device())
}

/// 版 0 の塗り方の説明を [`DESC`] に持つメモリ。
fn described(desc: [u32; 10]) -> BTreeMap<u32, u8> {
    let mut memory = memory(0);
    for (at, byte) in (DESC..).zip(desc.iter().flat_map(|word| word.to_le_bytes())) {
        memory.insert(at, byte);
    }
    memory
}

/// 受ける説明: 塗り方 2・3、捨てる面 1..=3 と、偏りと真偽値。
fn accepted() -> impl Strategy<Value = [u32; 10]> {
    (2u32..=3, 1u32..=3, 0u32..2, any::<i16>(), 0u32..2, 0u32..2).prop_map(|(fill, cull, front, bias, clip, scissor)| {
        [fill, cull, front, u32::from(bias.cast_unsigned()), 0, 0, clip, scissor, 0, 0]
    })
}

fn start(objects: &Objects<Kind>, memory: &mut BTreeMap<u32, u8>, out: u32) -> Step<Making, Placed> {
    let creating = Creating { objects, guest: Guest::sole(memory) };
    CreateRasterizerState::start(creating, (ComObject(THIS), Va::new(DESC), Va::new(out))).expect("作る")
}

proptest! {
    #[test]
    fn equal_descriptions_share_one_state(desc in accepted(), address in any::<u32>()) {
        let mut objects = device_table();
        let mut memory = described(desc);
        let Step::Ask(asked, next) = start(&objects, &mut memory, OUT) else {
            return Err(TestCaseError::fail("頼まない"));
        };
        let Which::New { kind, parents, held } = asked.which else {
            return Err(TestCaseError::fail("新しく作らない"));
        };
        let made = objects.place(*kind, parents, held).expect("状態");
        let creating = Creating { objects: &objects, guest: Guest::sole(&mut memory) };
        let done = CreateRasterizerState::resume(creating, next, address);
        let finished = matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(S_OK));
        prop_assert!(finished);
        prop_assert_eq!(written(&memory).first().copied().filter(|word| *word != 0xAAAA_AAAA), (address != 0xAAAA_AAAA).then_some(address));
        let Step::Ask(again, _) = start(&objects, &mut memory, OUT) else {
            return Err(TestCaseError::fail("頼まない"));
        };
        let shared = matches!(again.which, Which::Known(id) if id == made);
        prop_assert!(shared);
    }

    #[test]
    fn a_null_output_makes_nothing(desc in accepted()) {
        let objects = device_table();
        let mut memory = described(desc);
        let nothing = matches!(start(&objects, &mut memory, 0), Step::Done(answer) if answer == Answer::new(S_FALSE));
        prop_assert!(nothing);
    }
}
