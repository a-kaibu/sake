//! プロファイルの名前の関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Revision};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Operation, Step};

use super::*;

/// 装置と、その仮想関数の表。
const DEVICE: u32 = 0x3000;
const METHODS: u32 = 0x3100;
/// 名前の置き場。
const HEAP: u32 = 0x1_0000;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn only_this_version_is_accepted(d3d in any::<u32>(), d3dx in any::<u32>()) {
        let mut memory = BTreeMap::<u32, u8>::new();
        let wanted = u32::from(d3d & 0x7FFF_FFFF == 32 && d3dx == 35);
        prop_assert_eq!(check_version(Guest::sole(&mut memory), (Revision(d3d), Revision(d3dx))), Ok(Answer::new(wanted)));
    }

    #[test]
    fn the_names_are_placed_once(version in any::<u32>(), failed in any::<bool>()) {
        let mut memory: BTreeMap<u32, u8> = (HEAP..HEAP.saturating_add(0x100)).map(|at| (at, 0)).collect();
        memory.extend((DEVICE..).zip(METHODS.to_le_bytes()));
        memory.extend((METHODS.saturating_add(28)..).zip(0xA007u32.to_le_bytes()));
        let mut names = 0;
        let mut caps = vec![0u8; CAPS_BYTES];
        // VertexShaderVersion (語 49) と PixelShaderVersion (語 51)。
        for (at, high) in [(196, 0xFFFE_0000u32), (204, 0xFFFF_0000)] {
            if let Some(to) = caps.get_mut(at..).and_then(|rest| rest.first_chunk_mut::<4>()) {
                *to = (high | (version & 0x0303)).to_le_bytes();
            }
        }
        let device = (ComObject(DEVICE),);
        let none = VertexProfile::start(Naming { guest: Guest::sole(&mut memory), names: &mut names }, (ComObject(0),));
        prop_assert!(matches!(none, Ok(Step::Done(answer)) if answer == Answer::new(0)));
        let mut answers = Vec::new();
        for _ in 0..2 {
            let Ok(Step::Ask(Need::Call(invoke), next)) = PixelProfile::start(Naming { guest: Guest::sole(&mut memory), names: &mut names }, device) else {
                return Err(TestCaseError::fail("GetDeviceCaps を呼ばない"));
            };
            prop_assert_eq!(invoke.target, 0xA007);
            let reply = Returned { value: if failed { 0x8000_4005 } else { 0 }, blocks: vec![caps.clone()] };
            let mut step = PixelProfile::resume(Naming { guest: Guest::sole(&mut memory), names: &mut names }, next, reply);
            if let Ok(Step::Ask(Need::Take(size), next)) = step {
                prop_assert_eq!(size, 96);
                step = PixelProfile::resume(Naming { guest: Guest::sole(&mut memory), names: &mut names }, next, Returned { value: HEAP, blocks: Vec::new() });
            }
            let Ok(Step::Done(answer)) = step else { return Err(TestCaseError::fail("答えない")) };
            answers.push(answer.value);
        }
        prop_assert_eq!(answers.first(), answers.last());
        let named = answers.first().copied().unwrap_or(0);
        prop_assert_eq!(named != 0, names != 0 && !failed);
        if named != 0 {
            let text = Guest::sole(&mut memory).c_string(Va::new(named), 8).expect("読める番地").expect("0 で終わる名前");
            prop_assert!(text.starts_with(b"ps_"));
        }
    }
}
