use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;

use super::*;
use crate::borrow::bench::{DATA, OUT, SIZE, THIS, memory, run, table, word};
use crate::held::VertexBufferVersion;
use crate::planes::Owner;

fn buffers(numverts: u32) -> Table {
    table(Kind::VertexBuffer7(VertexBuffer7 { owner: Owner::borrowed(0), fvf: 0x1c4, numverts, memory: 0x5000, caps: 0x800, version: VertexBufferVersion::Seventh, optimized: false }))
}

proptest! {
    #[test]
    fn ddraw_vertex_buffer_locks_until_optimized(numverts in 1u32..1000, flags: u32) {
        let (mut held, mut memory) = (buffers(numverts), memory());
        let locked = run(&mut held, &mut memory, |s| vb_lock(s, (THIS, Flags(flags), DATA, SIZE))).unwrap();
        prop_assert_eq!((locked.value, word(&mut memory, DATA), word(&mut memory, SIZE)), (DD_OK, 0x5000, numverts.wrapping_mul(32)));
        prop_assert_eq!(run(&mut held, &mut memory, |s| vb_unlock(s, (THIS,))).unwrap().value, DD_OK);
        prop_assert_eq!(run(&mut held, &mut memory, |s| vb_get_desc(s, (THIS, OUT))).unwrap().value, DD_OK);
        prop_assert_eq!((word(&mut memory, Va::new(0x404)), word(&mut memory, Va::new(0x40c))), (0x800, numverts));
        let none = run(&mut held, &mut memory, |s| optimize(s, (THIS, ComObject(0), Flags(flags)))).unwrap();
        prop_assert_eq!(none.value, DDERR_INVALIDOBJECT);
        prop_assert!(run(&mut held, &mut memory, |s| optimize(s, (THIS, THIS, Flags(flags)))).is_err());
        prop_assert!(held.vertex_buffer(0).is_err());
        held.vertex_buffer_mut(THIS.0).unwrap().optimized = true;
        let refused = run(&mut held, &mut memory, |s| vb_lock(s, (THIS, Flags(flags), DATA, SIZE))).unwrap();
        prop_assert_eq!(refused.value, D3DERR_VERTEXBUFFEROPTIMIZED);
    }
}
