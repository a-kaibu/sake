//! テクスチャの要件と作成の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, D3dFormat, Extent as Side, Flags, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Operation, Step};

use super::*;
use crate::calls::{Math, Need};

const OUT: u32 = 0x100;
/// D3DPOOL_SCRATCH と D3DFMT_A8R8G8B8。
const SCRATCH: u32 = 3;
const A8R8G8B8: u32 = 21;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_missing_device_is_refused(side in 1i32..64, out in 1u32..) {
        let mut memory = BTreeMap::<u32, u8>::new();
        let state = Math { guest: Guest::sole(&mut memory), cpu: None };
        let step = CreateTexture::start(state, (ComObject(0), Side(side), Side(side), Side(1), Flags(0), D3dFormat(A8R8G8B8), ValueType(0), Va::new(out)));
        prop_assert!(matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(INVALIDCALL)));
    }

    #[test]
    fn a_scratch_texture_is_answered_without_the_device(width in 1u32..300) {
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT.saturating_add(4)).map(|at| (at, 0)).collect();
        memory.extend((OUT..).zip(width.to_le_bytes()));
        let state = Math { guest: Guest::sole(&mut memory), cpu: None };
        let args = (ComObject(1), Va::new(OUT), Va::new(0), Va::new(0), Flags(0), Va::new(0), ValueType(SCRATCH));
        let asked = CheckTextureRequirements::start(state, args);
        let Ok(Step::Ask(need, next)) = asked else { return Err(TestCaseError::fail("最後のエラーを置かない")) };
        prop_assert_eq!(need, Need::Note(WinError::MOD_NOT_FOUND));
        let state = Math { guest: Guest::sole(&mut memory), cpu: None };
        let done = CheckTextureRequirements::resume(state, next, Returned { value: 0, blocks: Vec::new() });
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(0)));
        let written = Guest::sole(&mut memory).words::<1>(Va::new(OUT));
        prop_assert!(written.is_ok_and(|[rounded]| rounded >= width));
    }
}
