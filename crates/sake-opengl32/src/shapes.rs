//! 形を描く関数 (glVertex・glEnd・glRect) と、ラスタの位置と、多角形の模様。

use sake_gl::order::perform::Issue;
use sake_gl::order::raster;
use sake_gl::order::rect::RectangleBehind;
use sake_gl::pixel::stipple;
use sake_gl::setters::vertex;

use sake::win::api::{Api, api};

use super::view::view;

/// 形を描く関数。
pub static APIS: [Api; 59] = [
    api!(Opengl32, "glEnd", step(view) Issue<raster::End>),
    api!(Opengl32, "glGetPolygonStipple", pure(view) stipple::get_polygon_stipple),
    api!(Opengl32, "glPolygonStipple", step(view) Issue<stipple::PolygonStipple>),
    api!(Opengl32, "glRasterPos2d", step(view) Issue<raster::RasterPos2<f64>>),
    api!(Opengl32, "glRasterPos2dv", step(view) Issue<raster::RasterPosBehind<f64, 2>>),
    api!(Opengl32, "glRasterPos2f", step(view) Issue<raster::RasterPos2<f32>>),
    api!(Opengl32, "glRasterPos2fv", step(view) Issue<raster::RasterPosBehind<f32, 2>>),
    api!(Opengl32, "glRasterPos2i", step(view) Issue<raster::RasterPos2<i32>>),
    api!(Opengl32, "glRasterPos2iv", step(view) Issue<raster::RasterPosBehind<i32, 2>>),
    api!(Opengl32, "glRasterPos2s", step(view) Issue<raster::RasterPos2<i16>>),
    api!(Opengl32, "glRasterPos2sv", step(view) Issue<raster::RasterPosBehind<i16, 2>>),
    api!(Opengl32, "glRasterPos3d", step(view) Issue<raster::RasterPos3<f64>>),
    api!(Opengl32, "glRasterPos3dv", step(view) Issue<raster::RasterPosBehind<f64, 3>>),
    api!(Opengl32, "glRasterPos3f", step(view) Issue<raster::RasterPos3<f32>>),
    api!(Opengl32, "glRasterPos3fv", step(view) Issue<raster::RasterPosBehind<f32, 3>>),
    api!(Opengl32, "glRasterPos3i", step(view) Issue<raster::RasterPos3<i32>>),
    api!(Opengl32, "glRasterPos3iv", step(view) Issue<raster::RasterPosBehind<i32, 3>>),
    api!(Opengl32, "glRasterPos3s", step(view) Issue<raster::RasterPos3<i16>>),
    api!(Opengl32, "glRasterPos3sv", step(view) Issue<raster::RasterPosBehind<i16, 3>>),
    api!(Opengl32, "glRasterPos4d", step(view) Issue<raster::RasterPos4<f64>>),
    api!(Opengl32, "glRasterPos4dv", step(view) Issue<raster::RasterPosBehind<f64, 4>>),
    api!(Opengl32, "glRasterPos4f", step(view) Issue<raster::RasterPos4<f32>>),
    api!(Opengl32, "glRasterPos4fv", step(view) Issue<raster::RasterPosBehind<f32, 4>>),
    api!(Opengl32, "glRasterPos4i", step(view) Issue<raster::RasterPos4<i32>>),
    api!(Opengl32, "glRasterPos4iv", step(view) Issue<raster::RasterPosBehind<i32, 4>>),
    api!(Opengl32, "glRasterPos4s", step(view) Issue<raster::RasterPos4<i16>>),
    api!(Opengl32, "glRasterPos4sv", step(view) Issue<raster::RasterPosBehind<i16, 4>>),
    api!(Opengl32, "glRectd", step(view) Issue<raster::Rectangle<f64>>),
    api!(Opengl32, "glRectdv", step(view) Issue<RectangleBehind<f64>>),
    api!(Opengl32, "glRectf", step(view) Issue<raster::Rectangle<f32>>),
    api!(Opengl32, "glRectfv", step(view) Issue<RectangleBehind<f32>>),
    api!(Opengl32, "glRecti", step(view) Issue<raster::Rectangle<i32>>),
    api!(Opengl32, "glRectiv", step(view) Issue<RectangleBehind<i32>>),
    api!(Opengl32, "glRects", step(view) Issue<raster::Rectangle<i16>>),
    api!(Opengl32, "glRectsv", step(view) Issue<RectangleBehind<i16>>),
    api!(Opengl32, "glVertex2d", pure(view) vertex::vertex2::<f64>),
    api!(Opengl32, "glVertex2dv", pure(view) vertex::vertex2_at::<f64>),
    api!(Opengl32, "glVertex2f", pure(view) vertex::vertex2::<f32>),
    api!(Opengl32, "glVertex2fv", pure(view) vertex::vertex2_at::<f32>),
    api!(Opengl32, "glVertex2i", pure(view) vertex::vertex2::<i32>),
    api!(Opengl32, "glVertex2iv", pure(view) vertex::vertex2_at::<i32>),
    api!(Opengl32, "glVertex2s", pure(view) vertex::vertex2::<i16>),
    api!(Opengl32, "glVertex2sv", pure(view) vertex::vertex2_at::<i16>),
    api!(Opengl32, "glVertex3d", pure(view) vertex::vertex3::<f64>),
    api!(Opengl32, "glVertex3dv", pure(view) vertex::vertex3_at::<f64>),
    api!(Opengl32, "glVertex3f", pure(view) vertex::vertex3::<f32>),
    api!(Opengl32, "glVertex3fv", pure(view) vertex::vertex3_at::<f32>),
    api!(Opengl32, "glVertex3i", pure(view) vertex::vertex3::<i32>),
    api!(Opengl32, "glVertex3iv", pure(view) vertex::vertex3_at::<i32>),
    api!(Opengl32, "glVertex3s", pure(view) vertex::vertex3::<i16>),
    api!(Opengl32, "glVertex3sv", pure(view) vertex::vertex3_at::<i16>),
    api!(Opengl32, "glVertex4d", pure(view) vertex::vertex4::<f64>),
    api!(Opengl32, "glVertex4dv", pure(view) vertex::vertex4_at::<f64>),
    api!(Opengl32, "glVertex4f", pure(view) vertex::vertex4::<f32>),
    api!(Opengl32, "glVertex4fv", pure(view) vertex::vertex4_at::<f32>),
    api!(Opengl32, "glVertex4i", pure(view) vertex::vertex4::<i32>),
    api!(Opengl32, "glVertex4iv", pure(view) vertex::vertex4_at::<i32>),
    api!(Opengl32, "glVertex4s", pure(view) vertex::vertex4::<i16>),
    api!(Opengl32, "glVertex4sv", pure(view) vertex::vertex4_at::<i16>),
];
