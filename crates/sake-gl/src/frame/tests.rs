//! 決まった入力と性質で確かめる。

use sake_geom::Point;
use sake_geom::Size;
use super::cells::Cells;
use super::{Bounds, Frame, Plane, cleared_depth, depth_value, fixed_depth, indexed, planes, read_plane};
use crate::format::{Depth, Format, Kind, Number};
use crate::names::{Side, StencilOp};
use crate::query::Look;
use crate::state::{Area, Groups};

fn format(number: u32) -> Format {
    Number::new(number).unwrap().format()
}

proptest::proptest! {
    #[test]
    fn only_a_double_buffered_back_side_reads_the_back(word in 0x400..0x40du32, number in 1..25u32) {
        if let Some(side) = Side::new(word) {
            let expected = if matches!(word, 0x402 | 0x405) { Plane::Back } else { Plane::Front };
            proptest::prop_assert_eq!(read_plane(side), expected);
        }
        if let Some(number) = Number::new(number) {
            let format = number.format();
            proptest::prop_assert_eq!(indexed(format), format.kind == Kind::Index);
        }
    }
}

#[test]
fn bounds_stay_inside_the_frame() {
    let bounds = Frame::new(format(1), Size { width: 16, height: 8 }).bounds();
    assert_eq!(bounds.within(Area { x: -3, y: 2, width: 10, height: 100 }), Bounds { left: 0, right: 7, bottom: 2, top: 8 });
    assert!(bounds.within(Area { x: -30, y: 2, width: 10, height: 1 }).is_empty());
    assert!(bounds.contains(Point { x: 15, y: 7 }) && !bounds.contains(Point { x: 16, y: 7 }) && !bounds.contains(Point { x: 15, y: 8 }));
}

#[test]
fn rows_go_in_and_out() {
    let mut frame = Frame::new(format(7), Size { width: 3, height: 2 });
    frame.line_mut(Plane::Back, 1).copy_from_slice(&[1, 2, 3]);
    assert_eq!((frame.pixels(Plane::Back), frame.line(Plane::Back, 1), frame.line(Plane::Back, 2)), (&[0, 0, 0, 1, 2, 3][..], &[1, 2, 3][..], &[][..]));
    assert_eq!((frame.spot(2, 1), frame.spot(3, 0), frame.row(1, 1, 3), frame.row(1, 1, 4)), (Some(5), None, 4..6, 0..0));
    assert_eq!((frame.format(), frame.size(), frame.alpha_at(0)), (format(7), Size { width: 3, height: 2 }, Some(0)));
    assert_eq!((frame.look(), [0, 1, 2].map(|y| frame.down(y))), (Look { height: 2, bits: [8; 3] }, [1, 0, 0]));
    let single = Frame::new(format(1), Size { width: 3, height: 2 });
    assert_eq!((single.pixels(Plane::Back).len(), single.alpha_at(0)), (0, None));
    let mut colored = Frame::new(format(9), Size { width: 1, height: 1 });
    colored.dress(Cells::new(format(9), false, &[[0; 3], [1, 2, 3], [4, 5, 6], [7, 8, 9]]));
    colored.write_index_at(Plane::Front, 0, 1, 1);
    colored.write_index_at(Plane::Front, 0, 0xff, 2);
    assert_eq!((colored.pixels(Plane::Front), colored.index_at(Plane::Front, 0), colored.channels().bits()), (&[0x0007_0809][..], 3, [8; 3]));
}

#[test]
fn resizing_keeps_the_top_left() {
    let mut frame = Frame::new(format(1), Size { width: 2, height: 2 });
    for (at, value) in (0..4).zip(1..) {
        frame.write_stencil(at, value, 0xff);
    }
    frame.resize(Size { width: 3, height: 3 });
    assert_eq!((frame.size(), frame.stencil.clone()), (Size { width: 3, height: 3 }, vec![0, 0, 0, 1, 2, 0, 3, 4, 0]));
    frame.resize(Size { width: 1, height: 1 });
    assert_eq!((frame.stencil, frame.depth.len(), frame.back.len()), (vec![3], 1, 0));
}

#[test]
fn stencil_operations_stay_in_the_written_bits() {
    let mut frame = Frame::new(format(1), Size { width: 1, height: 1 });
    let mut state = Groups::new(format(1), Size { width: 1, height: 1 }).stencil;
    state.reference = 0x5a;
    frame.write_stencil(0, 0xff, 0xff);
    let mut seen = Vec::new();
    for operation in [StencilOp::Incr, StencilOp::Keep, StencilOp::Replace, StencilOp::Invert, StencilOp::Zero, StencilOp::Decr] {
        frame.step_stencil(0, operation, state);
        seen.push(frame.stencil_at(0));
    }
    assert_eq!(seen, [0xff, 0xff, 0x5a, 0xa5, 0, 0]);
    state.write = 0x0f;
    frame.step_stencil(0, StencilOp::Invert, state);
    assert_eq!(frame.stencil_at(0), 0x0f);
}

#[test]
fn depths_become_fixed_points() {
    assert_eq!([fixed_depth(1.0, Depth::Bits32), fixed_depth(0.85, Depth::Bits32), fixed_depth(0.5, Depth::Bits16)], [1 << 32, 0xd999_9a00, 0x7ffe]);
    assert_eq!([cleared_depth(1.0, Depth::Bits32), cleared_depth(1.0, Depth::Bits16), cleared_depth(0.999, Depth::Bits32)], [0xffff_fffe, 0xfffe, 0xffbe_76c6]);
    assert_eq!([depth_value(1 << 32, Depth::Bits32), depth_value(0x7fff_ffff, Depth::Bits32), depth_value(0xfffe, Depth::Bits16)], [1.0, 0.5, 1.0]);
    assert_eq!([cleared_depth(0.5, Depth::Unorm24), cleared_depth(0.000_000_1, Depth::Unorm24), cleared_depth(0.5, Depth::Unorm16)], [0x0080_0000, 2, 0x8000]);
    assert_eq!([depth_value(0x0080_0000, Depth::Unorm24).to_bits(), depth_value(0x8000, Depth::Unorm16).to_bits()], [0x3f00_0001, 0x3f00_0080]);
    assert_eq!(Frame::new(format(1), Size { width: 1, height: 1 }).depth_at(0), 0);
}

#[test]
fn sides_choose_their_planes() {
    assert_eq!(planes(format(3), Side::FrontAndBack), [Plane::Front, Plane::Back]);
    assert_eq!(planes(format(1), Side::FrontAndBack), [Plane::Front]);
    assert_eq!(planes(format(3), Side::Back), [Plane::Back]);
    assert!(planes(format(3), Side::None).is_empty());
    assert_eq!([Side::Back, Side::Left].map(read_plane), [Plane::Back, Plane::Front]);
    assert!(indexed(format(9)) && !indexed(format(1)));
}

proptest::proptest! {
    #[test]
    fn normalized_depths_keep_their_integers(raw in proptest::prelude::any::<u32>()) {
        for depth in [Depth::Unorm16, Depth::Unorm24] {
            let most = Depth::most(depth).unwrap_or(u32::MAX);
            let value = raw & most;
            proptest::prop_assert_eq!(cleared_depth(f64::from(value) / f64::from(most), depth), value);
        }
    }

    #[test]
    fn images_go_in_and_out(pixels in proptest::collection::vec(proptest::prelude::any::<([u8; 4], u64, u8)>(), 6)) {
        let images = super::Images { color: pixels.iter().map(|&(color, ..)| color).collect(), depth: pixels.iter().map(|&(_, depth, _)| depth).collect(), stencil: pixels.iter().map(|&(.., stencil)| stencil).collect() };
        proptest::prop_assert_eq!(super::Frame::offscreen(([3, 2], crate::format::Depth::Bits32), &images).images(), images);
    }
}
