//! バッファを作る方法を、装置一つの表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{D3dFormat, D3dPool, DataLength, Flags};
use sake_winapi::guest::Va;

use super::*;
use crate::d3d8::bound::tests::lent;
use crate::d3d8::fixed::tests::{AT, DEVICE, Thing, World};

const OUT: Va = Va::new(AT);
/// 位置 (XYZ) だけの頂点の形。
const XYZ: u32 = 2;

fn invalid() -> Result<Step<NewBuffer, Va>, Halt> {
    Ok(Step::Done(Answer::new(INVALIDCALL)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_a_long_enough_buffer_is_asked_for(length in 0u32..100) {
        let mut world = World::new();
        world.put(AT, &[7]);
        let step = CreateBuffer::<Thing, Vertices>::start(lent(&mut world), (DEVICE, DataLength(length), Flags(0), Flags(XYZ), D3dPool(0), OUT));
        let asked = Asked { usage: 0, pool: 0, length, form: XYZ };
        let expected = if length >= 12 { Ok(Step::Ask(NewBuffer { owner: DEVICE.0, asked, indices: false }, OUT)) } else { invalid() };
        prop_assert_eq!(step, expected);
        let written: [u32; 1] = world.read(AT);
        prop_assert_eq!(written, [if length >= 12 { 7 } else { 0 }]);
        let resumed = CreateBuffer::<Thing, Vertices>::resume(lent(&mut world), OUT, 40);
        prop_assert_eq!(resumed, Ok(Step::Done(Answer::new(D3D_OK))));
        let written: [u32; 1] = world.read(AT);
        prop_assert_eq!(written, [40]);
    }

    #[test]
    fn an_unknown_index_format_is_invalid(format in prop_oneof![0u32..101, 103u32..200]) {
        let mut world = World::new();
        let step = CreateBuffer::<Thing, Indices>::start(lent(&mut world), (DEVICE, DataLength(64), Flags(0), D3dFormat(format), D3dPool(0), OUT));
        prop_assert_eq!(step, invalid());
        let step = CreateBuffer::<Thing, Indices>::start(lent(&mut world), (DEVICE, DataLength(64), Flags(0), D3dFormat(INDEX32), D3dPool(1), OUT));
        let asked = Asked { usage: 0, pool: 1, length: 64, form: INDEX32 };
        prop_assert_eq!(step, Ok(Step::Ask(NewBuffer { owner: DEVICE.0, asked, indices: true }, OUT)));
    }
}
