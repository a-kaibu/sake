//! 面を消す関数と、面の中で写す関数の行 (中身は [`sake_gl::render`])。

use sake_gl::order::paint;
use sake_gl::order::perform::Issue;

use sake::win::api::{Api, api};

use super::view::view;

/// 面を消す関数と、面の中で写す関数。
pub static APIS: [Api; 3] = [
    api!(Opengl32, "glAccum", narrow step(view) Issue<paint::Accum>),
    api!(Opengl32, "glClear", narrow step(view) Issue<paint::Clear>),
    api!(Opengl32, "glCopyPixels", narrow step(view) Issue<paint::CopyPixels>),
];
