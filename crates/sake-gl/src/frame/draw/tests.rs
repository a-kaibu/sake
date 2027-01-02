//! 決まった入力と性質で確かめる。

use crate::texture::Cloths;
use sake_geom::Point;
use crate::frame::scene;
use sake_geom::Size;
use super::{Axis, Brush, Paint, Stamp};
use crate::enable::Cap;
use crate::format::{Kind, Number};
use crate::frame::{Bounds, Plane};
use crate::image::{Element, Image, Packing, PixelFormat};
use crate::maps::Maps;
use crate::pixel::{Store, Transfer};

use crate::transfer::Change;

const WINDOW: Bounds = Bounds { left: 0, right: 16, bottom: 0, top: 16 };

#[test]
fn zoomed_pixels_cover_the_centers() {
    let stamp = Stamp::new([1.5, 1.5], [2.0, 3.0], false, WINDOW);
    assert_eq!([0, 1, 9].map(|at| stamp.across.cells(at)), [1..3, 3..5, 16..16]);
    assert_eq!([0, 1].map(|at| stamp.up.cells(at)), [2..5, 5..8]);
    let depth = Stamp::new([1.5, 1.5], [2.0, 3.0], true, WINDOW);
    assert_eq!(depth.across.cells(0), 2..4);
    let back = Stamp::new([4.0, 4.0], [-1.5, 0.25], false, WINDOW);
    assert_eq!([0, 1, 2].map(|at| back.across.cells(at)), [2..4, 1..2, 0..1]);
    assert_eq!([0, 1, 2, 3].map(|at| back.up.cells(at).len()), [0, 1, 0, 0]);
}

#[test]
fn plain_images_start_at_the_nearest_pixel() {
    let stamp = Stamp::new([1.5, -0.5], [1.0, 1.0], false, WINDOW);
    assert_eq!((stamp.across.cells(0), stamp.up.cells(0)), (2..3, 0..1));
    assert_eq!(Stamp::plain(Point { x: -2, y: 3 }, WINDOW).across.cells(2), 0..1);
}

#[test]
fn only_the_pixels_near_the_limits_are_read() {
    for (origin, zoom) in [(-20.3, 0.7), (40.0, -1.3), (3.0, 1.0), (0.5, 0.01), (2.0, 9.0), (1.0, 0.0)] {
        let axis = Axis { origin, zoom, upper: true, limits: Size { width: 2, height: 9 } };
        let reach = axis.reach(3000);
        assert!((0..3000).all(|at| reach.contains(&at) || axis.cells(at).is_empty()), "{origin} {zoom}");
        assert!(reach.end <= 3000);
    }
}

#[test]
fn elements_become_paints() {
    let (transfer, maps, store) = (Transfer { index_offset: 2, ..Transfer::START }, Maps::default(), Store::START);
    let change = Change { transfer: &transfer, maps: &maps };
    let made = |format, packing, kind, bytes: &[u8]| change.paints(&Image { width: 2, height: 1, format, packing }, &store, kind, bytes, 0, 2);
    let byte = Packing::Elements(Element::UnsignedByte);
    assert_eq!(made(PixelFormat::LuminanceAlpha, byte, Kind::Rgb, &[255, 0, 0, 255]), [Paint::Color([1.0, 1.0, 1.0, 0.0]), Paint::Color([0.0, 0.0, 0.0, 1.0])]);
    assert_eq!(made(PixelFormat::Bgra, byte, Kind::Rgb, &[255, 0, 0, 0]), [Paint::Color([0.0, 0.0, 1.0, 0.0])]);
    assert_eq!(made(PixelFormat::ColorIndex, byte, Kind::Index, &[7]), [Paint::Color([9.0, 0.0, 0.0, 0.0])]);
    assert_eq!(made(PixelFormat::StencilIndex, byte, Kind::Rgb, &[255]), [Paint::Stencil(1)]);
    assert_eq!(made(PixelFormat::DepthComponent, byte, Kind::Rgb, &[255]), [Paint::Depth(1 << 32)]);
    assert_eq!(made(PixelFormat::StencilIndex, Packing::Bits, Kind::Rgb, &[0x40]), [Paint::Stencil(2), Paint::Stencil(3)]);
    assert_eq!(made(PixelFormat::ColorIndex, Packing::Bits, Kind::Rgb, &[0x40]), [Paint::Color([0.0; 4]); 2]);
}

#[test]
fn paints_land_on_their_cells() {
    let format = Number::new(1).unwrap().format();
    let (mut frame, mut groups) = scene(format, Size { width: 4, height: 2 });
    groups.current.raster.color = [0.0, 0.0, 1.0, 1.0];
    let stamp = Stamp::new([1.0, 0.0], [2.0, 1.0], false, frame.bounds());
    let mut brush = Brush::new(&mut frame, &groups, Cloths::new());
    brush.row(&stamp, 0, &[Paint::Color([1.0, 0.0, 0.0, 1.0]), Paint::Depth(5), Paint::Stencil(9)], 0..1);
    brush.put(Paint::Stencil(9), 0..1, 1..2);
    assert_eq!(frame.line(Plane::Front, 0), [0, 0x00ff_0000, 0x00ff_0000, 0x0000_00ff]);
    assert_eq!((frame.stencil_at(4), frame.stencil_at(0)), (9, 0));
    groups.enables.switch(Cap::Fog, true);
    groups.current.raster.eye = 1000.0;
    Brush::new(&mut frame, &groups, Cloths::new()).put(Paint::Color([1.0; 4]), 1..2, 0..1);
    assert_eq!(frame.line(Plane::Front, 0), [0, 0x00ff_ffff, 0x00ff_0000, 0x0000_00ff], "テクスチャの無い画像には霧を掛けない");
    let mut brush = Brush::new(&mut frame, &groups, Cloths::new());
    brush.raster.color = [1.0; 4];
    brush.bits(&Stamp::plain(Point { x: 1, y: 0 }, Bounds { left: 0, right: 4, bottom: 0, top: 1 }), &Store::START, 0..1, (&[0x80], 0), 0..1);
    assert_eq!(frame.line(Plane::Front, 0), [0, 0, 0x00ff_0000, 0x0000_00ff], "ビットマップには掛ける");
}

#[test]
fn set_bits_take_the_raster_color() {
    let format = Number::new(1).unwrap().format();
    let (mut frame, groups) = scene(format, Size { width: 4, height: 1 });
    let stamp = Stamp::plain(Point { x: -1, y: 0 }, frame.bounds());
    Brush::new(&mut frame, &groups, Cloths::new()).bits(&stamp, &Store::START, 1..5, (&[0b0010_1000], 1), 0..1);
    assert_eq!(frame.line(Plane::Front, 0), [0, 0x00ff_ffff, 0, 0x00ff_ffff]);
}
