//! テクスチャの画像の関数 (glTexImage・glTexSubImage・glCopyTexImage・glCopyTexSubImage・glGetTexImage)。

use sake_gl::order::paint;
use sake_gl::order::perform::Issue;
use sake_gl::texture::images;

use sake::win::api::{Api, api};

use super::view::view;

/// テクスチャの画像の関数。
pub static APIS: [Api; 9] = [
    api!(Opengl32, "glCopyTexImage1D", narrow step(view) Issue<paint::CopyTexImage1d>),
    api!(Opengl32, "glCopyTexImage2D", narrow step(view) Issue<paint::CopyTexImage2d>),
    api!(Opengl32, "glCopyTexSubImage1D", narrow step(view) Issue<paint::CopyTexSubImage1d>),
    api!(Opengl32, "glCopyTexSubImage2D", narrow step(view) Issue<paint::CopyTexSubImage2d>),
    api!(Opengl32, "glGetTexImage", narrow pure(view) images::get_tex_image),
    api!(Opengl32, "glTexImage1D", narrow pure(view) images::tex_image_1d),
    api!(Opengl32, "glTexImage2D", narrow pure(view) images::tex_image_2d),
    api!(Opengl32, "glTexSubImage1D", narrow pure(view) images::tex_sub_image_1d),
    api!(Opengl32, "glTexSubImage2D", narrow pure(view) images::tex_sub_image_2d),
];
