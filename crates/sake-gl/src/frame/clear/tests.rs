//! 決まった入力と性質で確かめる。

use proptest::prelude::*;
use crate::frame::scene;
use sake_geom::Size;
use super::{Buffers, COLOR, Span};
use crate::enable::Cap;
use crate::error::GlError;
use crate::format::Number;
use crate::frame::cells::Cells;
use crate::frame::{Frame, Plane};
use crate::state::{Area, Groups};

fn start(number: u32) -> (Frame, Groups) {
    let format = Number::new(number).unwrap().format();
    scene(format, Size { width: 4, height: 2 })
}

#[test]
fn unknown_bits_are_refused() {
    assert_eq!(Buffers::new(0x4001), Err(GlError::InvalidValue));
    assert_eq!(Buffers::new(0x4700), Ok(Buffers { color: true, depth: true, stencil: true, accum: true }));
    assert_eq!(Buffers::new(0x100), Ok(Buffers { color: false, depth: true, stencil: false, accum: false }));
}

#[test]
fn clears_respect_the_masks() {
    let (mut frame, mut groups) = start(5);
    groups.color.clear = [1.0, 0.5, 0.0, 0.5];
    groups.color.mask = [1, 1, 0, 1];
    groups.stencil.clear = 0xff;
    groups.stencil.write = 0x0f;
    groups.enables.switch(Cap::ScissorTest, true);
    groups.scissor = Area { x: 1, y: 0, width: 2, height: 1 };
    frame.front.fill(0x0000_0001);
    frame.clear(&groups, Buffers::new(0x4700).unwrap());
    assert_eq!(frame.line(Plane::Front, 0), [1, 0x00ff_8001, 0x00ff_8001, 1]);
    assert_eq!((frame.alpha.get(1), frame.stencil_at(1), frame.depth_at(1), frame.depth_at(0)), (Some(&127), 0x0f, 0xffff_fffe, 0));
    groups.depth.write = 0;
    groups.depth.clear = 0.0;
    frame.clear(&groups, Buffers::new(0x100).unwrap());
    assert_eq!(frame.depth_at(1), 0xffff_fffe);
    let (mut index, mut groups) = start(29);
    groups.color.clear_index = 77.0;
    groups.color.index_mask = 0xf0;
    index.front.fill(3);
    index.clear(&groups, Buffers::new(COLOR).unwrap());
    assert_eq!(index.line(Plane::Front, 1), [0x43; 4]);
}

#[test]
fn halves_share_the_column_of_the_byte_before() {
    let columns = |left, right| (left..right).map(|x| Span { left, right, shared: true }.column(x)).collect::<Vec<_>>();
    assert_eq!(columns(0, 9), [None, Some(0), Some(0), Some(1), Some(1), Some(2), Some(2), Some(3), Some(4)]);
    assert_eq!(columns(1, 7), [1, 1, 2, 2, 3, 4].map(Some));
    assert_eq!(columns(3, 6), [3, 3, 4].map(Some));
}

#[test]
fn partial_clears_of_halves_share_columns() {
    let clear = |number: u32, mask: u8| {
        let (mut frame, mut groups) = start(number);
        (groups.color.clear_index, groups.color.index_mask) = (0.5, u32::from(mask));
        (groups.color.clear, groups.color.mask) = ([0.0, 0.0, 0.5, 0.0], [mask & 2, 1, 1, 1]);
        frame.clear(&groups, Buffers::new(COLOR).unwrap());
        frame.line(Plane::Front, 0).to_vec()
    };
    assert_eq!([clear(35, 1), clear(35, 0xf), clear(31, 1), clear(31, 2)], [[1, 1, 1, 0], [1, 0, 1, 0], [12, 12, 12, 0], [12, 0, 12, 0]].map(Vec::from));
}

#[test]
fn uneven_indexes_are_dithered() {
    let clear = |number: u32, index: f32, mask: u32, dithered: bool| {
        let (mut frame, mut groups) = start(number);
        frame.dress(Cells::new(frame.format(), false, &[[0; 3], [0x80, 0, 0], [0, 0x80, 0], [0x80, 0x80, 0]]));
        (groups.color.clear_index, groups.color.index_mask) = (index, mask);
        groups.enables.switch(Cap::Dither, dithered);
        frame.clear(&groups, Buffers::new(COLOR).unwrap());
        [0, 1].map(|y| frame.line(Plane::Front, y).to_vec())
    };
    assert_eq!([clear(29, 2.25, 0xff, true), clear(29, 2.25, 0xff, false), clear(29, 255.75, 0xff, false)], [[vec![3, 2, 3, 2], vec![2; 4]], [vec![2; 4], vec![2; 4]], [vec![0; 4], vec![0; 4]]]);
    // 32 ビットの面はディザを受けず、16 ビットの面には一つ前の番号の色の上の 8 ビットが入る。
    assert_eq!([clear(9, 2.5, 0xff, true), clear(23, 2.25, 0xff, true)], [[vec![0x0080_8000; 4], vec![0x0080_8000; 4]], [vec![1, 0x3c, 1, 0x3c], vec![0x3c; 4]]]);
    assert_eq!([clear(23, 2.0, 0xff, true), clear(23, 2.25, 3, true)], [[vec![0x1e0; 4], vec![0x1e0; 4]], [vec![0x3de0, 0x1e0, 0x3de0, 0x1e0], vec![0x1e0; 4]]]);
}

#[test]
fn dithered_clears_vary_by_pixel() {
    let (mut frame, mut groups) = start(19);
    groups.color.clear = [0.5; 4];
    frame.clear(&groups, Buffers::new(COLOR).unwrap());
    // 15.5 に (15.5・7.5・13.5・5.5) / 16 を足して切り捨てる。
    assert_eq!(frame.line(Plane::Front, 0), [0x4210, 0x3def, 0x4210, 0x3def]);
    groups.enables.switch(Cap::Dither, false);
    frame.clear(&groups, Buffers::new(COLOR).unwrap());
    assert_eq!(frame.line(Plane::Front, 0), [0x4210; 4]);
    let (mut frame, mut groups) = start(21);
    groups.color.clear = [0.3; 4];
    frame.clear(&groups, Buffers::new(COLOR).unwrap());
    assert_eq!(frame.alpha, [0x4c; 8]);
}

proptest! {
    /// 32 ビットの面を全ての成分を書いて消すと、はさみの内側の全ての画素が、255 倍して半分を足し切り捨てた色になる。
    #[test]
    fn whole_clears_fill_one_colour(color in prop::array::uniform3(0.0f32..=1.0), x in 0i32..4, width in 0u32..5) {
        let (mut frame, mut groups) = start(5);
        groups.color.clear = [color[0], color[1], color[2], 1.0];
        groups.enables.switch(Cap::ScissorTest, true);
        groups.scissor = Area { x, y: 0, width, height: 2 };
        frame.front.fill(7);
        frame.clear(&groups, Buffers::new(COLOR).unwrap());
        let [red, green, blue] = color.map(|value| (0u16..=255).filter(|&level| f32::from(level) <= value * 255.0 + 0.5).map(u32::from).max().unwrap());
        let expected = red << 16 | green << 8 | blue;
        for y in 0..2 {
            for (held, column) in frame.line(Plane::Front, y).iter().zip(0..) {
                prop_assert_eq!(*held, if column >= x && column < x + i32::try_from(width).unwrap() { expected } else { 7 });
            }
        }
    }
}
