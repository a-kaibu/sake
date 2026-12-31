use proptest::prelude::*;
use sake_raster::soft3d::vertex::Vertex;

use super::{Drawing, render};
use crate::borrow::bench::{THIS, memory, run, surface, table};
use crate::codes::DD_OK;
use crate::draw::Shown;
use crate::faces::SurfaceVersion;
use crate::figures::Figures;
use crate::objects::{Kind, Object};
use crate::planes::Backing;

/// 描画先の面の番地。
const TARGET: u32 = 0x50;

proptest! {
    #[test]
    fn ddraw_render_of_nothing_only_presents_the_target(behind: bool) {
        let mut target = surface(0, SurfaceVersion::Seventh);
        target.backing = behind.then_some(Backing { pixels: 0x200, reserved: 0x20 });
        let mut table = table(Kind::Device7(Box::new(crate::create::device::made_on(TARGET))));
        table.objects.insert(TARGET, Object { refs: 1, kind: Kind::Surface(Box::new(target)), serial: 1 });
        let mut memory = memory();
        let before = memory.clone();
        let mut shown = Shown::default();
        let empty: Figures<Vertex> = Figures { points: Vec::new(), segments: Vec::new(), triangles: Vec::new() };
        let drawn = run(&mut table, &mut memory, |mut state| render(&mut state, THIS.0, Drawing::Screen(empty, None, Vec::new()), &mut shown));
        prop_assert_eq!(drawn.ok(), behind.then_some(DD_OK));
        prop_assert_eq!(shown.present, if behind { vec![TARGET] } else { Vec::new() });
        prop_assert_eq!(memory, before);
    }
}
