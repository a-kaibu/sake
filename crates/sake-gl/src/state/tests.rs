//! 決まった入力と性質で確かめる。

use sake_geom::Point;
use sake_geom::Size;
use super::{Area, Groups, MAX_VIEWPORT};
use crate::enable::Mask;
use crate::error::GlError;
use crate::format::Number;
use crate::texture::blend::Blend;
use crate::names::{HintMode, HintTarget, MatrixMode, PolygonMode, Shade};

fn groups(number: u32) -> Groups {
    Groups::new(Number::new(number).unwrap().format(), Size { width: 16, height: 16 })
}

#[test]
fn placing_keeps_the_depth_range() {
    let mut placed = groups(1);
    placed.viewport.depth = [1.0, 0.0];
    placed.place(Size { width: 8, height: 4 });
    assert_eq!((placed.viewport.area.width, placed.scissor.height, placed.viewport.depth), (8, 4, [1.0, 0.0]));
}

#[test]
fn contexts_start_as_measured() {
    assert_eq!((groups(1).color.index_mask, groups(9).color.index_mask, groups(29).color.index_mask), (0, 0xff, 0xff));
    assert_eq!((groups(1).stencil.mask, groups(1).viewport.area.width), (0xff, 16));
}

#[test]
fn areas_have_no_negative_size() {
    assert_eq!(Area::new(Point { x: -3, y: -4 }, Size { width: 0, height: 20_000 }).unwrap().held(), Area { x: -3, y: -4, width: 0, height: MAX_VIEWPORT });
    assert_eq!((Area::new(Point { x: 0, y: 0 }, Size { width: -1, height: 0 }), Area::new(Point { x: 0, y: 0 }, Size { width: 0, height: -1 })), (Err(GlError::InvalidValue), Err(GlError::InvalidValue)));
}

/// 組のビットごとに、変わった欄だけが戻る。
#[test]
fn pops_restore_only_the_mask() {
    let saved = groups(1);
    let mut changed = saved;
    changed.current.index = 5.0;
    changed.point_size = 5.0;
    changed.line.width = 5.0;
    changed.polygon.modes = [PolygonMode::Line; 2];
    changed.shade = Shade::Flat;
    changed.lighting.two_sided = true;
    changed.fog.density = 5.0;
    changed.transfer.map_color = true;
    changed.depth.write = 0;
    changed.clear_accum = [1.0; 4];
    changed.stencil.clear = 5;
    changed.viewport.depth = [1.0, 0.0];
    changed.matrix = MatrixMode::Texture;
    changed.color.clear = [1.0; 4];
    changed.hints.set(HintTarget::Fog, HintMode::Nicest);
    changed.scissor.x = 5;
    changed.stipple = [5; 32];
    changed.list_base = 7;
    changed.env.mode = Blend::Replace;
    let mut all = changed;
    all.restore(&saved, Mask(u32::MAX));
    assert_eq!(all, saved);
    let restored = (0..20).filter(|bit| {
        let mut one = changed;
        one.restore(&saved, Mask(1 << bit));
        one != changed
    });
    assert_eq!(restored.collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 15, 17, 18, 19]);
}
