//! ゲストのメモリの画像を出し入れする関数 (glReadPixels・glDrawPixels・glBitmap)。


use sake::win::api::{Api, api};
use sake_gl::render::calls::{Bits, DrawPixels, Images, ReadPixels};

use super::contexts::wgl;

/// 画像を出し入れする関数。
pub static APIS: [Api; 3] = [
    api!(Opengl32, "glBitmap", narrow step(wgl) Images<Bits>),
    api!(Opengl32, "glDrawPixels", narrow step(wgl) Images<DrawPixels>),
    api!(Opengl32, "glReadPixels", narrow step(wgl) Images<ReadPixels>),
];
