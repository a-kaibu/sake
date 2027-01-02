//! Windows の OpenGL 1.1 のソフトウェアの実装 (GL_RENDERER が「GDI Generic」) と同じ値を出す計算。
//!
//! 3D の装置の無い機械で opengl32.dll が見せるもの (docs/measured/opengl32.md)。ゲストのメモリも DC も知らない。

#[cfg(flux)]
extern crate flux_core;

pub mod array;
pub mod blending;
pub mod buffer;
pub mod cases;
pub mod command;
pub mod component;
pub mod context;
pub mod driver;
pub mod enable;
pub mod error;
pub mod extension;
pub mod fog;
pub mod held;
pub mod hint;
pub mod format;
pub mod frame;
pub mod framebuffer;
pub mod glu;
pub mod image;
pub mod light;
pub mod list;
pub mod maps;
pub mod matrix;
pub mod memory;
pub mod names;
pub mod number;
pub mod order;
pub mod pixel;
pub mod query;
pub mod range;
pub mod render;
pub mod select;
pub mod feedback;
pub mod raster;
pub mod shader;
pub mod setters;
pub mod shape;
pub mod shared;
pub mod shine;
pub mod stack;
pub mod state;
pub mod surface;
pub mod texture;
pub mod transfer;
pub mod value;
pub mod view;
