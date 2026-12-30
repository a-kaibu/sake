//! 画素の形式の関数の表の行 (中身は [`sake_gl::driver::pixel`]) と、入れ替えの行。

use sake_gl::driver::calls::Aimed;
use sake_gl::driver::pixel;
use sake_gl::driver::swap::{self, Swap};

use sake::win::api::{Api, api};

use super::contexts::wgl;

/// 画素の形式と入れ替えの関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "wglChoosePixelFormat", narrow step(wgl) Aimed<pixel::ChooseFormat>),
    api!(Opengl32, "wglDescribePixelFormat", narrow step(wgl) Aimed<pixel::DescribeFormat>),
    api!(Opengl32, "wglGetPixelFormat", narrow step(wgl) Aimed<pixel::GetFormat>),
    api!(Opengl32, "wglSetPixelFormat", narrow step(wgl) Aimed<pixel::SetFormat>),
    api!(Opengl32, "wglSwapBuffers", narrow step(wgl) Swap<swap::Buffers>),
    api!(Opengl32, "wglSwapMultipleBuffers", narrow step(wgl) Swap<swap::Multiple>),
];
