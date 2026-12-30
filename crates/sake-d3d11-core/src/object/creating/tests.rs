//! 状態を作る方法の性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Param};

use super::super::testing::{OUT, THIS, a_device, memory, table, words as written};
use super::*;

/// 説明の語の番地。
const DESC: u32 = 0x4000;

/// 初めの中身の並びの番地。
const DATA: u32 = 0x5000;
/// 殻が取った区画の番地。
const REGION: u32 = 0x6000;

/// 語の並びを番地 `at` に置く。
fn put(memory: &mut BTreeMap<u32, u8>, at: u32, words: &[u32]) {
    memory.extend((at..).zip(words.iter().flat_map(|word| word.to_le_bytes())));
}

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

    #[test]
    fn a_buffer_is_made_with_its_first_bytes(value in any::<u8>(), dynamic in any::<bool>()) {
        let objects = device_table();
        let mut memory = memory(0);
        let usage = if dynamic { 2 } else { 0 };
        let access = if dynamic { 0x1_0000 } else { 0 };
        put(&mut memory, DESC, &[16, usage, 1, access, 0, 0]);
        put(&mut memory, DATA, &[OUT.saturating_add(16), 0, 0]);
        for at in 0..16 {
            memory.insert(OUT.saturating_add(16).saturating_add(at), value);
        }
        let args = (ComObject(THIS), Va::new(DESC), Va::new(DATA), Va::new(OUT));
        let step = |memory: &mut BTreeMap<u32, u8>| CreateBuffer::start(Creating { objects: &objects, guest: Guest::sole(memory) }, args);
        let Ok(Step::Ask(first, next)) = step(&mut memory) else {
            return Err(TestCaseError::fail("頼まない"));
        };
        let shown = if dynamic {
            let reserved = matches!(first, Building::Reserve(16));
            prop_assert!(reserved);
            for at in 0..16 {
                memory.insert(REGION.saturating_add(at), 0);
            }
            let Ok(Step::Ask(shown, _)) = CreateBuffer::resume(Creating { objects: &objects, guest: Guest::sole(&mut memory) }, next, REGION) else {
                return Err(TestCaseError::fail("面を頼まない"));
            };
            prop_assert!((0..16).all(|at| memory.get(&REGION.saturating_add(at)) == Some(&value)));
            shown
        } else {
            first
        };
        let new = matches!(shown, Building::Show(Making { which: Which::New { .. }, face: Face::Main, then: None }));
        prop_assert!(new);
    }

    #[test]
    fn a_wrong_description_is_declined(address in 0u32..1) {
        let objects = device_table();
        let args = (ComObject(THIS), Va::new(address), Va::new(0), Va::new(OUT));
        let ten = (ComObject(THIS), Va::new(address), Va::new(0), Va::new(OUT));
        let mut bytes = memory(0);
        let declined = |step: Result<Step<Building, Next>, Halt>| matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(0x8007_0057));
        macro_rules! check {
            ($($name:ident: $args:ident),*) => {$(
                let step = $name::start(Creating { objects: &objects, guest: Guest::sole(&mut bytes) }, $args);
                prop_assert!(declined(step), stringify!($name));
            )*};
        }
        check!(CreateBuffer: args, CreateTexture1D: args, CreateTexture2D: args, CreateTexture3D: args, CreateTexture2D1: args, CreateTexture3D1: args);
        check!(CreateBuffer10: ten, CreateTexture1D10: ten, CreateTexture2D10: ten, CreateTexture3D10: ten);
        prop_assert_eq!(written(&bytes).first().copied(), Some(0));
    }

    #[test]
    fn surfaces_are_listed_one_by_one(count in 1u32..4) {
        let objects = device_table();
        let mut bytes = memory(0);
        put(&mut bytes, DESC, &[4, 4, 28, 1, 0]);
        let creating = Creating { objects: &objects, guest: Guest::sole(&mut bytes) };
        let args = (ComObject(THIS), Va::new(DESC), Param(count), Param(0x20), Va::new(0), Va::new(OUT));
        let mut step = CreateSurface::start(creating, args);
        for slot in 0..count {
            let Ok(Step::Ask(asked, next)) = step else {
                return Err(TestCaseError::fail("面を頼まない"));
            };
            prop_assert_eq!(asked.then, Some(Face::DxgiSurface));
            step = CreateSurface::resume(Creating { objects: &objects, guest: Guest::sole(&mut bytes) }, next, slot.saturating_add(1));
        }
        let finished = matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(S_OK));
        prop_assert!(finished);
        let listed: Vec<u32> = (1..=count).collect();
        prop_assert_eq!(written(&bytes), listed);
    }
}
