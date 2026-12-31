//! 決まった入力と性質で確かめる。

use crate::frame::scene;
use sake_geom::Size;
use super::{Distance, Figure, Fragment, Pen, Rounding};
use super::write::Storing;
use crate::enable::Cap;
use crate::format::{Color, Format, Number};
use crate::frame::{Frame, Plane};
use crate::names::{Compare, DestFactor, LogicOp, Side, SourceFactor, StencilOp};
use crate::state::{Area, Groups};

fn format(number: u32) -> Format {
    Number::new(number).unwrap().format()
}

fn start(number: u32) -> (Frame, Groups) {
    scene(format(number), Size { width: 4, height: 4 })
}

fn dot(x: u32, y: u32, color: [f32; 4]) -> Fragment {
    Fragment { x, y, color, distance: Distance::Window(0.5), rounding: Rounding::Nearest, figure: Figure::Area }
}

const WHITE: [f32; 4] = [1.0; 4];

#[test]
fn spans_keep_the_spare_byte() {
    let (mut frame, groups) = start(1);
    if let Some(held) = frame.pixels_mut(Plane::Front).get_mut(0) {
        *held = 0x8c6f_5235;
    }
    Pen::new(&mut frame, &groups, None).put_span(&dot(0, 0, WHITE));
    assert_eq!(frame.pixels_mut(Plane::Front).first().map(|held| held & super::SPARE), Some(0x8c00_0000));
}

#[test]
fn fragments_pass_every_test() {
    let (mut frame, mut groups) = start(1);
    groups.enables.switch(Cap::ScissorTest, true);
    groups.scissor = Area { x: 1, y: 1, width: 1, height: 1 };
    groups.enables.switch(Cap::AlphaTest, true);
    groups.color.alpha = (Compare::Greater, 0.5);
    groups.enables.switch(Cap::StencilTest, true);
    groups.stencil.compare = Compare::Equal;
    groups.stencil.reference = 0;
    groups.stencil.operations = [StencilOp::Invert, StencilOp::Incr, StencilOp::Decr];
    groups.enables.switch(Cap::DepthTest, true);
    frame.depth.fill(1 << 31);
    let mut pen = Pen::new(&mut frame, &groups, None);
    assert_eq!((pen.bounds().left, pen.bounds().right, pen.groups().scissor.x), (1, 2, 1));
    // はさみの外、薄すぎるアルファ、奥 (ステンシルが 1 になる)、ステンシルが違う (反転する)。
    pen.put(&dot(0, 0, WHITE));
    pen.put(&dot(1, 1, [1.0, 1.0, 1.0, 0.25]));
    assert_eq!(pen.frame.stencil_at(5), 0);
    pen.put(&dot(1, 1, WHITE));
    assert_eq!((pen.frame.stencil_at(5), pen.frame.depth_at(5)), (1, 1 << 31));
    pen.put(&dot(1, 1, WHITE));
    assert_eq!(pen.frame.stencil_at(5), 0xfe);
    assert!(frame.pixels(Plane::Front).iter().all(|raw| *raw == 0));
    frame.stencil.fill(0);
    groups.stencil.operations = [StencilOp::Keep; 3];
    Pen::new(&mut frame, &groups, None).put(&Fragment { distance: Distance::Window(0.25), ..dot(1, 1, WHITE) });
    assert_eq!((frame.pixels(Plane::Front).iter().filter(|raw| **raw == 0x00ff_ffff).count(), frame.depth_at(5)), (1, 1 << 30));
    groups.color.draw = Side::None;
    assert!(Pen::new(&mut frame, &groups, None).bounds().is_empty());
}

#[test]
fn stencil_images_write_only_stencil() {
    let (mut frame, mut groups) = start(1);
    groups.stencil.write = 0xf0;
    Pen::new(&mut frame, &groups, None).put_stencil(3, 0, 0xab);
    Pen::new(&mut frame, &groups, None).put_stencil(4, 0, 0xab);
    assert_eq!((frame.stencil_at(3), frame.stencil.iter().filter(|value| **value != 0).count()), (0xa0, 1));
}

#[test]
fn indexes_are_written_through_the_mask() {
    let (mut frame, mut groups) = start(29);
    groups.color.index_mask = 0x3c;
    Pen::new(&mut frame, &groups, None).put(&dot(0, 0, [255.9, 0.0, 0.0, 0.0]));
    assert_eq!(frame.line(Plane::Front, 0).first(), Some(&0x3c));
    groups.enables.switch(Cap::IndexLogicOp, true);
    groups.color.logic = LogicOp::Xor;
    Pen::new(&mut frame, &groups, None).put(&dot(0, 0, [4.0, 0.0, 0.0, 0.0]));
    assert_eq!(frame.line(Plane::Front, 0).first(), Some(&0x38));
}

#[test]
fn kept_alpha_is_not_written() {
    let (mut frame, groups) = start(5);
    Pen::new(&mut frame, &groups, None).put(&dot(0, 0, [0.0, 0.0, 0.0, 0.25]));
    let written = frame.alpha_at(0);
    Pen::new(&mut frame, &groups, None).put_keeping_alpha(&dot(0, 0, [1.0, 1.0, 1.0, 1.0]));
    assert_eq!((frame.alpha_at(0), frame.line(Plane::Front, 0).first()), (written, Some(&0x00ff_ffff)));
}

#[test]
fn colors_are_rounded_as_measured() {
    let stored = |rounding, color, whole| Storing { rounding, threshold: None, color, whole }.stored([0.5, 0.25, 0.75, 0.5], if color == Color::Bits16 { [5, 5, 5, 8] } else { [8, 8, 8, 0] });
    assert_eq!(stored(Rounding::Nearest, Color::Bits32, true), [127, 63, 191, 0]);
    assert_eq!(stored(Rounding::Nearest, Color::Bits24, true), [127, 63, 191, 0]);
    assert_eq!(stored(Rounding::Image, Color::Bits32, true), [127, 63, 191, 0]);
    // プログラムの色の真ん中の値 (127.5、63.75、191.25) は偶数の側。
    assert_eq!(stored(Rounding::Program, Color::Bits32, true), [128, 64, 191, 0]);
    assert_eq!(stored(Rounding::Nearest, Color::Bits16, true), [15, 7, 23, 127]);
    assert_eq!(stored(Rounding::Nearest, Color::Bits16, false), [16, 8, 23, 127]);
    assert_eq!(stored(Rounding::Image, Color::Bits16, true), [16, 8, 23, 127]);
    // 混ぜて、書かない成分とビットの演算を通す。
    let (mut frame, mut groups) = start(5);
    groups.enables.switch(Cap::Blend, true);
    groups.color.blend = (SourceFactor::One, DestFactor::One);
    groups.color.mask = [1, 0, 1, 1];
    for _ in 0..2 {
        Pen::new(&mut frame, &groups, None).put(&dot(0, 0, [0.25, 1.0, 0.0, 0.25]));
    }
    assert_eq!((frame.line(Plane::Front, 0).first(), frame.alpha_at(0)), (Some(&0x007e_0000), Some(126)));
    groups.enables.switch(Cap::ColorLogicOp, true);
    groups.color.logic = LogicOp::Set;
    Pen::new(&mut frame, &groups, None).put(&dot(0, 0, [0.0; 4]));
    assert_eq!((frame.line(Plane::Front, 0).first(), frame.alpha_at(0)), (Some(&0x00ff_00ff), Some(255)));
}
