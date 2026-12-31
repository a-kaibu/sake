use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::step::{Operation as _, Step};

use super::{CreateExecuteBuffer, CreateVertexBuffer3, CreateVertexBuffer7};
use crate::borrow::bench::{DATA, OUT, THIS, memory, poke, run, table};
use crate::codes::{D3DERR_INVALIDVERTEXFORMAT, E_INVALIDARG};
use crate::faces::{Direct3dVersion, DrawVersion, Maker};
use crate::held::Device;
use crate::making::Build;
use crate::objects::{Kind, Object};

const DRAW: u32 = 0x50;

proptest! {
    #[test]
    fn ddraw_vertex_buffers_ask_for_their_bytes(count in 0u32..1000, tl: bool) {
        let mut table = table(Kind::Direct3d { owner: DRAW, version: Direct3dVersion::Third });
        table.objects.insert(DRAW, Object { refs: 1, kind: Kind::Device(Box::new(Device::new(DrawVersion::Fourth, Maker::Old))), serial: 1 });
        let mut memory = memory();
        let fvf = if tl { 0x1c4u32 } else { 0 };
        for (word, value) in [16u32, 0, fvf, count].into_iter().enumerate() {
            poke(&mut memory, DATA.wrapping_add(u32::try_from(word).unwrap().wrapping_mul(4)), &value.to_le_bytes());
        }
        let step = run(&mut table, &mut memory, |state| CreateVertexBuffer3::start(state, (THIS, DATA, OUT, Flags(0), ComObject(0)))).unwrap();
        match (count, tl) {
            (0, _) => prop_assert!(matches!(step, Step::Done(answer) if answer.value == E_INVALIDARG)),
            (_, false) => prop_assert!(matches!(step, Step::Done(answer) if answer.value == D3DERR_INVALIDVERTEXFORMAT)),
            (_, true) => prop_assert!(matches!(step, Step::Ask(Build::Pages(bytes), _) if bytes == count.wrapping_mul(32))),
        }
        if let Some(Kind::Direct3d { version, .. }) = table.objects.get_mut(&THIS.0).map(|object| &mut object.kind) {
            *version = Direct3dVersion::Seventh;
        }
        if let Some(Kind::Device(device)) = table.objects.get_mut(&DRAW).map(|object| &mut object.kind) {
            **device = Device::new(DrawVersion::Seventh, Maker::Ex);
        }
        let seventh = run(&mut table, &mut memory, |state| CreateVertexBuffer7::start(state, (THIS, DATA, OUT, ComObject(0))));
        // 頂点があれば、位置の無い FVF でも大きさ 0 のページを頼む。
        if count == 0 {
            prop_assert!(matches!(seventh, Ok(Step::Done(answer)) if answer.value == E_INVALIDARG));
        } else {
            let bytes = count.wrapping_mul(if tl { 32 } else { 0 });
            prop_assert!(matches!(seventh, Ok(Step::Ask(Build::Pages(asked), _)) if asked == bytes));
        }
    }

    #[test]
    fn ddraw_execute_buffers_take_only_a_size(outer: u32) {
        let mut table = table(Kind::Direct3d { owner: DRAW, version: Direct3dVersion::First });
        let step = run(&mut table, &mut memory(), |state| CreateExecuteBuffer::start(state, (THIS, DATA, OUT, ComObject(outer))));
        prop_assert!(step.map(drop).is_err());
    }
}
