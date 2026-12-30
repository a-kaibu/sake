//! テクスチャの画像の関数 (glTexImage・glTexSubImage・glCopyTexImage・glCopyTexSubImage・glGetTexImage)。

use sake_gl::order::{NewLevel, OldLevel, Order};
use sake_gl::texture::Target;
use sake_gl::texture::images;
use sake_gl::texture::upload::{Rect, Size};

use sake::win::api::{Api, api};
use sake::win::args::{Coord, Extent, GlEnum, GlInt};

use super::commands::Do;
use super::view::view;

mod copy;

pub(super) use copy::{copy_part, copy_whole};

/// テクスチャの画像の関数。
pub static APIS: [Api; 9] = [
    api!(Opengl32, "glCopyTexImage1D", Do(|(GlEnum(word), GlInt(level), GlEnum(internal), Coord(x), Coord(y), Extent(width), GlInt(border)): (GlEnum, GlInt, GlEnum, Coord, Coord, Extent, GlInt)| Order::CopyTexture(NewLevel { target: Target::Line, word, level, internal, size: Size { width, height: 1, border } }, [x, y]))),
    api!(Opengl32, "glCopyTexImage2D", Do(|(GlEnum(word), GlInt(level), GlEnum(internal), Coord(x), Coord(y), Extent(width), Extent(height), GlInt(border)): (GlEnum, GlInt, GlEnum, Coord, Coord, Extent, Extent, GlInt)| Order::CopyTexture(NewLevel { target: Target::Plane, word, level, internal, size: Size { width, height, border } }, [x, y]))),
    api!(Opengl32, "glCopyTexSubImage1D", Do(|(GlEnum(word), GlInt(level), GlInt(to), Coord(x), Coord(y), Extent(width)): (GlEnum, GlInt, GlInt, Coord, Coord, Extent)| Order::CopyTexturePart(OldLevel { target: Target::Line, word, level, rect: Rect { x: to, y: 0, width, height: 1 } }, [x, y]))),
    api!(Opengl32, "glCopyTexSubImage2D", Do(|(GlEnum(word), GlInt(level), GlInt(left), GlInt(bottom), Coord(x), Coord(y), Extent(width), Extent(height)): (GlEnum, GlInt, GlInt, GlInt, Coord, Coord, Extent, Extent)| Order::CopyTexturePart(OldLevel { target: Target::Plane, word, level, rect: Rect { x: left, y: bottom, width, height } }, [x, y]))),
    api!(Opengl32, "glGetTexImage", narrow pure(view) images::get_tex_image),
    api!(Opengl32, "glTexImage1D", narrow pure(view) images::tex_image_1d),
    api!(Opengl32, "glTexImage2D", narrow pure(view) images::tex_image_2d),
    api!(Opengl32, "glTexSubImage1D", narrow pure(view) images::tex_sub_image_1d),
    api!(Opengl32, "glTexSubImage2D", narrow pure(view) images::tex_sub_image_2d),
];
