use proptest::prelude::*;
use sake_winapi::invoke::Argument;

use super::*;
use crate::listed::Listed;
use crate::object::Face;
use crate::source::Objects;
use crate::testing::{SOURCE, TARGETS, lent, source_memory};

const SCALER: u32 = 0x100;

/// 呼んだ源の答え。`blocks` は渡した場所の中身。
fn returned(value: u32, blocks: &[&[u8]]) -> Supplied {
    Supplied::Returned(Returned { value, blocks: blocks.iter().map(|block| block.to_vec()).collect() })
}

proptest! {
    #[test]
    fn a_guest_source_is_asked_until_it_is_scaled(width in 1_u32..100, height in 1_u32..100, wide in 1_u32..100, high in 1_u32..100, mode in 0_u32..5) {
        let (mut objects, mut listed, mut memory) = (Objects::default(), Listed::default(), source_memory());
        objects.insert(Face::Scaler, SCALER, Object::Scaler(Scaler_::New));
        let args = (ComObject(SCALER), ComObject(SOURCE), Span(wide), Span(high), EnumNumber(mode));
        let mut step = InitializeScaler::start(lent(&mut objects, &mut listed, &mut memory), args);
        let size = [width.to_le_bytes(), height.to_le_bytes()];
        let mut calls = Vec::new();
        while let Ok(Step::Ask(Wanted::Call(invoke), next)) = step {
            let slot = invoke.target.wrapping_sub(TARGETS);
            calls.push(slot);
            let answer = match slot {
                0 => returned(0x8000_4002, &[&[], &[0; 4]]),
                3 => returned(0, &[&size[0], &size[1]]),
                4 => returned(0, &[&sake_num::guid(0x6FDD_C324_4E03_4BFE_B185_3D77_768D_C90C)]),
                _ => returned(1, &[]),
            };
            assert_eq!(invoke.args.first(), Some(&Argument::Value(SOURCE)));
            step = InitializeScaler::resume(lent(&mut objects, &mut listed, &mut memory), next, answer);
        }
        let done = matches!(step, Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(done);
        let scaled = matches!(objects.kind_ref(SCALER), Some(Object::GuestScaler(scaled)) if scaled.source == SOURCE && scaled.transform == 0);
        prop_assert!(scaled);
        prop_assert_eq!(calls, vec![0, 4, 0, 1, 4, 4, 3, 0]);
    }
}
