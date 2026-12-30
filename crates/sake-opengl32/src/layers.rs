//! 重ねの面の関数の表の行 (中身は [`sake_gl::driver::pixel`]) と、wglSwapLayerBuffers の行。

use sake::win::api::{Api, api};
use sake_gl::driver::calls::Aimed;
use sake_gl::driver::pixel;
use sake_gl::driver::swap::{self, Swap};

use super::contexts::wgl;

/// 重ねの面の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "wglCreateLayerContext", narrow step(wgl) Aimed<pixel::CreateLayerContext>),
    api!(Opengl32, "wglDescribeLayerPlane", narrow step(wgl) Aimed<pixel::DescribeLayerPlane>),
    api!(Opengl32, "wglGetLayerPaletteEntries", narrow step(wgl) Aimed<pixel::LayerPaletteEntries>),
    api!(Opengl32, "wglRealizeLayerPalette", narrow step(wgl) Aimed<pixel::RealizeLayerPalette>),
    api!(Opengl32, "wglSetLayerPaletteEntries", narrow step(wgl) Aimed<pixel::LayerPaletteEntries>),
    api!(Opengl32, "wglSwapLayerBuffers", narrow step(wgl) Swap<swap::Layers>),
];
