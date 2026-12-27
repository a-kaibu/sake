//! 画素の範囲と、画素の取り出しの証明。

use sake_geom::Point;
use super::super::form::BGRA;
use super::*;

/// 全ての範囲: 全体の範囲の幅と高さは画素の数で、逆さまの向きの長さは 0。重なる範囲はどちらよりも広くない。
#[kani::proof]
#[kani::unwind(9)]
fn d2d_areas_meet() {
    let pixels: [u32; 2] = kani::any();
    let area = Area { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    assert!(Area::whole(pixels.into()).sides() == pixels.into());
    let Size { width, height } = area.sides();
    assert!(width == if area.right > area.left { area.right - area.left } else { 0 });
    assert!(height == if area.bottom > area.top { area.bottom - area.top } else { 0 });
    let Size { width: across, height: down } = area.intersect(Area::whole(pixels.into())).sides();
    assert!(across <= width.min(pixels[0]) && down <= height.min(pixels[1]));
}

/// 全ての色: 取り出した画素は書いた色を持ち、元の画素は無くなる。写しに書いても、写す前の画素は変わらない。
#[kani::proof]
#[kani::unwind(9)]
fn d2d_images_are_taken() {
    let (first, second): (Pixel, Pixel) = (kani::any(), kani::any());
    let mut image = Image { pixels: [1, 1], format: Format { code: BGRA, alpha: 1 }, data: Rc::new(vec![0; 4]) };
    image.paint(Point { x: 0, y: 0 }, first);
    let mut other = image.clone();
    other.paint(Point { x: 0, y: 0 }, second);
    let held = image.take();
    assert!(held.color(Point { x: 0, y: 0 }) == Some(first) && other.color(Point { x: 0, y: 0 }) == Some(second));
    assert!(image.pixels() == [0, 0] && image.color(Point { x: 0, y: 0 }).is_none());
}
