//! 面を消す・写す呼び出しと、表示リストの呼び出し (glAccum・glClear・glCopyPixels・glBlitFramebuffer・glCopyTexImage・glCopyTexSubImage・glGenerateMipmap・glCallList・glListBase)。

use sake_winapi::args::{Coord, Extent, GlBits, GlEnum, GlInt, SingleBits};
use sake_winapi::step::Halt;

use super::perform::Makes;
use super::{NewLevel, OldLevel, Order};
use crate::frame::blit::{Blit, Corners};
use crate::texture::Target;
use crate::texture::upload::{Rect, Size};
use crate::view::View;

/// `glAccum(op, value)`。
#[derive(Debug)]
pub struct Accum;

impl Makes for Accum {
    type Args = (GlEnum, SingleBits);

    fn make(_state: View<'_>, (GlEnum(operation), SingleBits(value)): Self::Args) -> Result<Option<Order>, Halt> {
        Ok(Some(Order::Accum(operation, f32::from_bits(value))))
    }
}

/// `glClear(mask)`。
#[derive(Debug)]
pub struct Clear;

impl Makes for Clear {
    type Args = (GlBits,);

    fn make(_state: View<'_>, (GlBits(bits),): Self::Args) -> Result<Option<Order>, Halt> {
        Ok(Some(Order::Clear(bits)))
    }
}

/// `glCopyPixels(x, y, width, height, type)`。
#[derive(Debug)]
pub struct CopyPixels;

impl Makes for CopyPixels {
    type Args = (Coord, Coord, Extent, Extent, GlEnum);

    fn make(_state: View<'_>, (Coord(x), Coord(y), Extent(width), Extent(height), GlEnum(source)): Self::Args) -> Result<Option<Order>, Halt> {
        Ok(Some(Order::CopyPixels([x, y, width, height], source)))
    }
}

/// `glCopyTexImage1D(target, level, internalformat, x, y, width, border)`。
#[derive(Debug)]
pub struct CopyTexImage1d;

impl Makes for CopyTexImage1d {
    type Args = (GlEnum, GlInt, GlEnum, Coord, Coord, Extent, GlInt);

    fn make(_state: View<'_>, (GlEnum(word), GlInt(level), GlEnum(internal), Coord(x), Coord(y), Extent(width), GlInt(border)): Self::Args) -> Result<Option<Order>, Halt> {
        let new = NewLevel { target: Target::Line, word, level, internal, size: Size { width, height: 1, border } };
        Ok(Some(Order::CopyTexture(new, [x, y])))
    }
}

/// `glCopyTexImage2D(target, level, internalformat, x, y, width, height, border)`。
#[derive(Debug)]
pub struct CopyTexImage2d;

impl Makes for CopyTexImage2d {
    type Args = (GlEnum, GlInt, GlEnum, Coord, Coord, Extent, Extent, GlInt);

    fn make(_state: View<'_>, (GlEnum(word), GlInt(level), GlEnum(internal), Coord(x), Coord(y), Extent(width), Extent(height), GlInt(border)): Self::Args) -> Result<Option<Order>, Halt> {
        let new = NewLevel { target: Target::Plane, word, level, internal, size: Size { width, height, border } };
        Ok(Some(Order::CopyTexture(new, [x, y])))
    }
}

/// `glCopyTexSubImage1D(target, level, xoffset, x, y, width)`。
#[derive(Debug)]
pub struct CopyTexSubImage1d;

impl Makes for CopyTexSubImage1d {
    type Args = (GlEnum, GlInt, GlInt, Coord, Coord, Extent);

    fn make(_state: View<'_>, (GlEnum(word), GlInt(level), GlInt(to), Coord(x), Coord(y), Extent(width)): Self::Args) -> Result<Option<Order>, Halt> {
        let old = OldLevel { target: Target::Line, word, level, rect: Rect { x: to, y: 0, width, height: 1 } };
        Ok(Some(Order::CopyTexturePart(old, [x, y])))
    }
}

/// `glCopyTexSubImage2D(target, level, xoffset, yoffset, x, y, width, height)`。
#[derive(Debug)]
pub struct CopyTexSubImage2d;

impl Makes for CopyTexSubImage2d {
    type Args = (GlEnum, GlInt, GlInt, GlInt, Coord, Coord, Extent, Extent);

    fn make(_state: View<'_>, (GlEnum(word), GlInt(level), GlInt(left), GlInt(bottom), Coord(x), Coord(y), Extent(width), Extent(height)): Self::Args) -> Result<Option<Order>, Halt> {
        let old = OldLevel { target: Target::Plane, word, level, rect: Rect { x: left, y: bottom, width, height } };
        Ok(Some(Order::CopyTexturePart(old, [x, y])))
    }
}

/// `glCallList(list)`。
#[derive(Debug)]
pub struct CallList;

impl Makes for CallList {
    type Args = (GlEnum,);

    fn make(_state: View<'_>, (GlEnum(name),): Self::Args) -> Result<Option<Order>, Halt> {
        Ok(Some(Order::Call(name)))
    }
}

/// `glListBase(base)`。
#[derive(Debug)]
pub struct ListBase;

impl Makes for ListBase {
    type Args = (GlEnum,);

    fn make(_state: View<'_>, (GlEnum(base),): Self::Args) -> Result<Option<Order>, Halt> {
        Ok(Some(Order::ListBase(base)))
    }
}

/// `glBlitFramebuffer(srcX0, srcY0, srcX1, srcY1, dstX0, dstY0, dstX1, dstY1, mask, filter)`。
#[derive(Debug)]
pub struct BlitFramebuffer;

impl Makes for BlitFramebuffer {
    type Args = (Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord, GlBits, GlEnum);

    fn make(_state: View<'_>, (Coord(left), Coord(bottom), Coord(right), Coord(top), Coord(x0), Coord(y0), Coord(x1), Coord(y1), GlBits(mask), GlEnum(filter)): Self::Args) -> Result<Option<Order>, Halt> {
        let blit = Blit { from: Corners { left, bottom, right, top }, to: Corners { left: x0, bottom: y0, right: x1, top: y1 }, mask, filter };
        Ok(Some(Order::Blit(blit)))
    }
}

/// `glGenerateMipmap(target)`。
#[derive(Debug)]
pub struct GenerateMipmap;

impl Makes for GenerateMipmap {
    type Args = (GlEnum,);

    fn make(_state: View<'_>, (GlEnum(target),): Self::Args) -> Result<Option<Order>, Halt> {
        Ok(Some(Order::Mipmap(target)))
    }
}
