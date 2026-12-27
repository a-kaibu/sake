//! バッファの方法を、バッファ一つの表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags, Offset};
use sake_winapi::guest::Va;

use super::*;
use crate::common::table::Object;
use crate::d3d8::resource::tests::{AT, World};

const THIS: ComObject = ComObject(1);
const OTHER: ComObject = ComObject(2);

struct Thing(Option<Buffer>);

impl Buffered for Thing {
    fn buffer(&self) -> Option<&Buffer> {
        self.0.as_ref()
    }
}

/// 頂点バッファ一つと、バッファでない物一つの世界。
fn world(base: u32, length: u32) -> World<Thing> {
    let buffer = Buffer { usage: 8, pool: 1, length, form: 101, base: Va::new(base) };
    World::over([(THIS.0, Object::new(1, None, Thing(Some(buffer)))), (OTHER.0, Object::new(1, None, Thing(None)))])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_buffer_is_locked_at_the_offset(base in any::<u32>(), offset in any::<u32>()) {
        let mut world = world(base, 16);
        prop_assert_eq!(lock(world.lent(), (THIS, Offset(offset), DataLength(0), Va::new(AT), Flags(0))), Ok(Answer::new(D3D_OK)));
        let written: [u32; 1] = world.read(AT);
        prop_assert_eq!(written, [base.wrapping_add(offset)]);
        prop_assert_eq!(unlock(world.lent(), (THIS,)), Ok(Answer::new(D3D_OK)));
        prop_assert_eq!(unlock(world.lent(), (OTHER,)), Err(Halt::Refused(D3d8Case::NotDirect3dObject.into())));
    }

    #[test]
    fn a_buffer_describes_itself(length in any::<u32>()) {
        let mut world = world(0, length);
        prop_assert_eq!(vertex_desc(world.lent(), (THIS, Va::new(AT))), Ok(Answer::new(D3D_OK)));
        let desc: [u32; 6] = world.read(AT);
        prop_assert_eq!(desc, [100, 6, 8, 1, length, 101]);
        prop_assert_eq!(index_desc(world.lent(), (THIS, Va::new(AT))), Ok(Answer::new(D3D_OK)));
        let desc: [u32; 5] = world.read(AT);
        prop_assert_eq!(desc, [101, 7, 8, 1, length]);
    }
}
