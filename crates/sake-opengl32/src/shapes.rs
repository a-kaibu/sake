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
    api!(Opengl32, "glEnd", narrow step(view) Issue<raster::End>),
    api!(Opengl32, "glGetPolygonStipple", narrow pure(view) stipple::get_polygon_stipple),
    api!(Opengl32, "glPolygonStipple", narrow step(view) Issue<stipple::PolygonStipple>),
    api!(Opengl32, "glRasterPos2d", narrow step(view) Issue<raster::RasterPos2<f64>>),
    api!(Opengl32, "glRasterPos2dv", narrow step(view) Issue<raster::RasterPosBehind<f64, 2>>),
    api!(Opengl32, "glRasterPos2f", narrow step(view) Issue<raster::RasterPos2<f32>>),
    api!(Opengl32, "glRasterPos2fv", narrow step(view) Issue<raster::RasterPosBehind<f32, 2>>),
    api!(Opengl32, "glRasterPos2i", narrow step(view) Issue<raster::RasterPos2<i32>>),
    api!(Opengl32, "glRasterPos2iv", narrow step(view) Issue<raster::RasterPosBehind<i32, 2>>),
    api!(Opengl32, "glRasterPos2s", narrow step(view) Issue<raster::RasterPos2<i16>>),
    api!(Opengl32, "glRasterPos2sv", narrow step(view) Issue<raster::RasterPosBehind<i16, 2>>),
    api!(Opengl32, "glRasterPos3d", narrow step(view) Issue<raster::RasterPos3<f64>>),
    api!(Opengl32, "glRasterPos3dv", narrow step(view) Issue<raster::RasterPosBehind<f64, 3>>),
    api!(Opengl32, "glRasterPos3f", narrow step(view) Issue<raster::RasterPos3<f32>>),
    api!(Opengl32, "glRasterPos3fv", narrow step(view) Issue<raster::RasterPosBehind<f32, 3>>),
    api!(Opengl32, "glRasterPos3i", narrow step(view) Issue<raster::RasterPos3<i32>>),
    api!(Opengl32, "glRasterPos3iv", narrow step(view) Issue<raster::RasterPosBehind<i32, 3>>),
    api!(Opengl32, "glRasterPos3s", narrow step(view) Issue<raster::RasterPos3<i16>>),
    api!(Opengl32, "glRasterPos3sv", narrow step(view) Issue<raster::RasterPosBehind<i16, 3>>),
    api!(Opengl32, "glRasterPos4d", narrow step(view) Issue<raster::RasterPos4<f64>>),
    api!(Opengl32, "glRasterPos4dv", narrow step(view) Issue<raster::RasterPosBehind<f64, 4>>),
    api!(Opengl32, "glRasterPos4f", narrow step(view) Issue<raster::RasterPos4<f32>>),
    api!(Opengl32, "glRasterPos4fv", narrow step(view) Issue<raster::RasterPosBehind<f32, 4>>),
    api!(Opengl32, "glRasterPos4i", narrow step(view) Issue<raster::RasterPos4<i32>>),
    api!(Opengl32, "glRasterPos4iv", narrow step(view) Issue<raster::RasterPosBehind<i32, 4>>),
    api!(Opengl32, "glRasterPos4s", narrow step(view) Issue<raster::RasterPos4<i16>>),
    api!(Opengl32, "glRasterPos4sv", narrow step(view) Issue<raster::RasterPosBehind<i16, 4>>),
    api!(Opengl32, "glRectd", narrow step(view) Issue<raster::Rectangle<f64>>),
    api!(Opengl32, "glRectdv", narrow step(view) Issue<RectangleBehind<f64>>),
    api!(Opengl32, "glRectf", narrow step(view) Issue<raster::Rectangle<f32>>),
    api!(Opengl32, "glRectfv", narrow step(view) Issue<RectangleBehind<f32>>),
    api!(Opengl32, "glRecti", narrow step(view) Issue<raster::Rectangle<i32>>),
    api!(Opengl32, "glRectiv", narrow step(view) Issue<RectangleBehind<i32>>),
    api!(Opengl32, "glRects", narrow step(view) Issue<raster::Rectangle<i16>>),
    api!(Opengl32, "glRectsv", narrow step(view) Issue<RectangleBehind<i16>>),
    api!(Opengl32, "glVertex2d", narrow pure(view) vertex::vertex2::<f64>),
    api!(Opengl32, "glVertex2dv", narrow pure(view) vertex::vertex2_at::<f64>),
    api!(Opengl32, "glVertex2f", narrow pure(view) vertex::vertex2::<f32>),
    api!(Opengl32, "glVertex2fv", narrow pure(view) vertex::vertex2_at::<f32>),
    api!(Opengl32, "glVertex2i", narrow pure(view) vertex::vertex2::<i32>),
    api!(Opengl32, "glVertex2iv", narrow pure(view) vertex::vertex2_at::<i32>),
    api!(Opengl32, "glVertex2s", narrow pure(view) vertex::vertex2::<i16>),
    api!(Opengl32, "glVertex2sv", narrow pure(view) vertex::vertex2_at::<i16>),
    api!(Opengl32, "glVertex3d", narrow pure(view) vertex::vertex3::<f64>),
    api!(Opengl32, "glVertex3dv", narrow pure(view) vertex::vertex3_at::<f64>),
    api!(Opengl32, "glVertex3f", narrow pure(view) vertex::vertex3::<f32>),
    api!(Opengl32, "glVertex3fv", narrow pure(view) vertex::vertex3_at::<f32>),
    api!(Opengl32, "glVertex3i", narrow pure(view) vertex::vertex3::<i32>),
    api!(Opengl32, "glVertex3iv", narrow pure(view) vertex::vertex3_at::<i32>),
    api!(Opengl32, "glVertex3s", narrow pure(view) vertex::vertex3::<i16>),
    api!(Opengl32, "glVertex3sv", narrow pure(view) vertex::vertex3_at::<i16>),
    api!(Opengl32, "glVertex4d", narrow pure(view) vertex::vertex4::<f64>),
    api!(Opengl32, "glVertex4dv", narrow pure(view) vertex::vertex4_at::<f64>),
    api!(Opengl32, "glVertex4f", narrow pure(view) vertex::vertex4::<f32>),
    api!(Opengl32, "glVertex4fv", narrow pure(view) vertex::vertex4_at::<f32>),
    api!(Opengl32, "glVertex4i", narrow pure(view) vertex::vertex4::<i32>),
    api!(Opengl32, "glVertex4iv", narrow pure(view) vertex::vertex4_at::<i32>),
    api!(Opengl32, "glVertex4s", narrow pure(view) vertex::vertex4::<i16>),
    api!(Opengl32, "glVertex4sv", narrow pure(view) vertex::vertex4_at::<i16>),
];
