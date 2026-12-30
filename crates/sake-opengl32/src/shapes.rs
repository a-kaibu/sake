//! 形を描く関数 (glVertex・glEnd・glRect) と、ラスタの位置と、多角形の模様。

use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_gl::order::Order;
use sake_gl::order::perform::Issue;
use sake_gl::order::rect::RectangleBehind;
use sake_gl::pixel::stipple;

use sake::win::api::{Api, api};

use super::commands::{Behind, Do};
use super::view::view;

/// 形を描く関数。
pub static APIS: [Api; 59] = [
    api!(Opengl32, "glEnd", Do(|(): ()| Order::End)),
    api!(Opengl32, "glGetPolygonStipple", narrow pure(view) stipple::get_polygon_stipple),
    api!(Opengl32, "glPolygonStipple", narrow step(view) Issue<stipple::PolygonStipple>),
    api!(Opengl32, "glRasterPos2d", Do(|place: [f64; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2dv", Behind(|place: [f64; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2f", Do(|place: [f32; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2fv", Behind(|place: [f32; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2i", Do(|place: [i32; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2iv", Behind(|place: [i32; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2s", Do(|place: [i16; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2sv", Behind(|place: [i16; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos3d", Do(|place: [f64; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3dv", Behind(|place: [f64; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3f", Do(|place: [f32; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3fv", Behind(|place: [f32; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3i", Do(|place: [i32; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3iv", Behind(|place: [i32; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3s", Do(|place: [i16; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3sv", Behind(|place: [i16; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos4d", Do(|place: [f64; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4dv", Behind(|place: [f64; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4f", Do(|place: [f32; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4fv", Behind(|place: [f32; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4i", Do(|place: [i32; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4iv", Behind(|place: [i32; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4s", Do(|place: [i16; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4sv", Behind(|place: [i16; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRectd", Do(|[left, bottom, right, top]: [f64; 4]| rectangle([left, bottom], [right, top]))),
    api!(Opengl32, "glRectdv", narrow step(view) Issue<RectangleBehind<f64>>),
    api!(Opengl32, "glRectf", Do(|[left, bottom, right, top]: [f32; 4]| rectangle([left, bottom], [right, top]))),
    api!(Opengl32, "glRectfv", narrow step(view) Issue<RectangleBehind<f32>>),
    api!(Opengl32, "glRecti", Do(|[left, bottom, right, top]: [i32; 4]| rectangle([left, bottom], [right, top]))),
    api!(Opengl32, "glRectiv", narrow step(view) Issue<RectangleBehind<i32>>),
    api!(Opengl32, "glRects", Do(|[left, bottom, right, top]: [i16; 4]| rectangle([left, bottom], [right, top]))),
    api!(Opengl32, "glRectsv", narrow step(view) Issue<RectangleBehind<i16>>),
    api!(Opengl32, "glVertex2d", Do(|place: [f64; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2dv", Behind(|place: [f64; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2f", Do(|place: [f32; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2fv", Behind(|place: [f32; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2i", Do(|place: [i32; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2iv", Behind(|place: [i32; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2s", Do(|place: [i16; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2sv", Behind(|place: [i16; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex3d", Do(|place: [f64; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3dv", Behind(|place: [f64; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3f", Do(|place: [f32; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3fv", Behind(|place: [f32; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3i", Do(|place: [i32; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3iv", Behind(|place: [i32; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3s", Do(|place: [i16; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3sv", Behind(|place: [i16; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex4d", Do(|place: [f64; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4dv", Behind(|place: [f64; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4f", Do(|place: [f32; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4fv", Behind(|place: [f32; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4i", Do(|place: [i32; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4iv", Behind(|place: [i32; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4s", Do(|place: [i16; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4sv", Behind(|place: [i16; 4]| Command::Vertex(at4(place)))),
];

/// 平らな位置。
///
/// # 契約
/// - 後: z が 0 で w が 1 の位置 @test(sake::guests gldraw::the_default_host_matches_windows)
fn at2<T: Component>([x, y]: [T; 2]) -> [f32; 4] {
    [x.number(), y.number(), 0.0, 1.0]
}

/// 位置。
///
/// # 契約
/// - 後: w が 1 の位置 @test(sake::guests gldraw::the_default_host_matches_windows)
fn at3<T: Component>([x, y, z]: [T; 3]) -> [f32; 4] {
    [x.number(), y.number(), z.number(), 1.0]
}

/// 四つの成分の位置。
///
/// # 契約
/// - 後: 同じ値の位置 @test(sake::guests gldraw::the_default_host_matches_windows)
fn at4<T: Component>(place: [T; 4]) -> [f32; 4] {
    place.map(Component::number)
}

/// 向かい合う角の矩形。
///
/// # 契約
/// - 後: 倍率を掛けない座標 @test(sake::guests gldraw::the_default_host_matches_windows)
fn rectangle<T: Component>(from: [T; 2], to: [T; 2]) -> Order {
    Order::Rectangle([from, to].map(|corner| corner.map(Component::number)))
}
