use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::Va;

use super::*;
use crate::borrow::bench::{DATA, OUT, THIS, memory, poke, run};
use crate::device7::tests::devices;
use crate::devices::Rasterizer;
use crate::objects::{Kind, Object, Table};
use crate::planes::Owner;
use crate::scene::{Backdrop, Viewport};
use crate::view::Window;

/// ビューポートの番地。
const VIEWPORT: ComObject = ComObject(0x50);

fn held(device: bool) -> Table {
    let mut table = devices(Rasterizer::Rgb, true);
    let window = Window { area: [0, 0, 4, 2], clip: [0xbf80_0000, 0x3f80_0000, 0x4000_0000, 0x4000_0000, 0, 0x3f80_0000] };
    let viewport = Viewport { owner: Owner::borrowed(0), device: device.then_some(THIS.0), window: Some(window), background: None, lights: Vec::new(), depth: None::<Backdrop> };
    table.objects.insert(VIEWPORT.0, Object { refs: 1, kind: Kind::Viewport(Box::new(viewport)), serial: 3 });
    table
}

proptest! {
    #[test]
    fn ddraw_transform_vertices_needs_a_device_and_a_sized_record(flags in 0..4_u32, size in prop_oneof![Just(52_u32), Just(0)]) {
        let (mut table, mut memory) = (held(true), memory());
        let data: Vec<u8> = [size, 0x200, 32, 0x300, 32, 0x400, 0, 0, 0, 0, 0, 0, 0].iter().flat_map(|word| word.to_le_bytes()).collect();
        poke(&mut memory, DATA, &data);
        let made = run(&mut table, &mut memory, |s| transform_vertices(s, (VIEWPORT, DataLength(0), DATA, Flags(flags), OUT))).unwrap();
        let taken = size == 52 && Clipping::of_flags(flags).is_some();
        prop_assert_eq!(made.value, if taken { DD_OK } else { E_INVALIDARG });
        let mut lone = held(false);
        let lonely = run(&mut lone, &mut memory, |s| transform_vertices(s, (VIEWPORT, DataLength(0), DATA, Flags(1), OUT)));
        prop_assert_eq!(lonely.is_err(), size == 52);
        prop_assert_eq!(run(&mut table, &mut memory, |s| light_elements(s, (VIEWPORT, DataLength(flags), Va::new(0)))).unwrap().value, E_NOTIMPL);
    }
}
