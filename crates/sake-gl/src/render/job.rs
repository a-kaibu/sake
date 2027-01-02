//! 面を使う仕事と、呼び出しの時の確かめ。

use sake_geom::{Point, Size};
use sake_mem::guest::Va;
use sake_save::Save;
use sake_winapi::step::Halt;

use super::{Refusal, checked, refusal};
use crate::cases::GlCase;
use crate::context::Context;
use crate::error::GlError;
use crate::frame::blit::Blit;
use crate::frame::clear::Buffers;
use crate::frame::copy::Copy;
use crate::framebuffer::Way;
use crate::image::{Direction, Image};
use crate::names::Primitive;
use crate::order::{Bitmap, Kept, NewLevel, OldLevel, Order, Picture};
use crate::pixel::Store;
use crate::shared::Shared;
use crate::shape::camera::Vertex;
use crate::texture::Target;
use crate::texture::upload::{Elements, Spot, Whole};

/// 画像の画素のある所。
#[derive(Clone, Debug, Save)]
pub enum Source {
    /// ゲストのメモリの番地。
    Guest(Store, Va),
    /// リストに取っておいた行。
    Kept(Kept),
}

impl Source {
    /// 画像の並び (GL_UNPACK_*)。
    pub(super) const fn store(&self) -> Store {
        match self {
            Source::Guest(store, _) | Source::Kept(Kept { store, .. }) => *store,
        }
    }
}

/// glReadPixels の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 窓の左と下。
    pub corner: [i32; 2],
    /// 幅と高さ。
    pub size: [i32; 2],
    /// 画素の形式の語と型の語。
    pub kind: [u32; 2],
    /// 書く番地。
    pub out: Va,
}

/// 面を使う仕事。
#[derive(Clone, Debug, Save)]
pub enum Job {
    /// ラスタの位置 (glRasterPos)。
    Raster([f32; 4]),
    /// 矩形 (glRect)。
    Rectangle([[f32; 2]; 2]),
    /// 渡された頂点の形 (glEnd)。
    Shape(Primitive, Vec<Vertex>),
    /// 面を消す (glClear)。
    Clear(u32),
    /// 累積 (glAccum)。
    Accum(u32, f32),
    /// 面の写し (glCopyPixels)。
    Copy {
        /// 写す矩形。
        area: [i32; 4],
        /// 写す面の語。
        source: u32,
        /// 読む側と描く側が違うフレームバッファーか。
        apart: bool,
    },
    /// 矩形の写し (glBlitFramebuffer)。
    Blit(Blit),
    /// 画像を描く (glDrawPixels)。
    Pixels(Picture, Source),
    /// 一ビットずつの画像を描く (glBitmap)。
    Bits(Bitmap, Source),
    /// 画素を読む (glReadPixels)。
    Read(Reading),
    /// 面から新しい段を作る (glCopyTexImage)。
    Whole(NewLevel, [i32; 2]),
    /// 面で段の一部を替える (glCopyTexSubImage)。
    Part(OldLevel, [i32; 2]),
}

/// 一ビットずつの画像。
///
/// # Errors
///
/// 負の大きさは [`GlError::InvalidValue`]。
pub(super) fn bits_of([width, height]: [i32; 2]) -> Result<Image, GlError> {
    let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else { return Err(GlError::InvalidValue) };
    Ok(Image { width, height, format: crate::image::PixelFormat::ColorIndex, packing: crate::image::Packing::Bits })
}

/// 画像 `picture` を今の文脈で描くときの形。
pub(super) fn drawn(context: &Context, Picture { size, format, kind }: Picture) -> Result<Image, GlError> {
    Image::new(size.into(), Elements { format, kind }, Direction::Draw, context.format.kind)
}

/// `glReadPixels` の読む画像の形。
pub(super) fn read_image(context: &Context, Reading { size: [width, height], kind: [format, kind], .. }: Reading) -> Result<Image, GlError> {
    Image::new(Size { width, height }, Elements { format, kind }, Direction::Read, context.format.kind)
}

impl Job {
    /// 面を使う呼び出しの仕事。
    pub(super) fn new(order: Order) -> Option<Job> {
        Some(match order {
            Order::RasterAt(place) => Job::Raster(place),
            Order::Rectangle(corners) => Job::Rectangle(corners),
            Order::Clear(bits) => Job::Clear(bits),
            Order::Accum(operation, value) => Job::Accum(operation, value),
            Order::CopyPixels(area, source) => Job::Copy { area, source, apart: false },
            Order::Blit(blit) => Job::Blit(blit),
            Order::DrawPixels(picture, kept) => Job::Pixels(picture, Source::Kept(kept)),
            Order::DrawBits(bitmap, kept) => Job::Bits(bitmap, Source::Kept(kept)),
            Order::CopyTexture(new, corner) => Job::Whole(new, corner),
            Order::CopyTexturePart(old, corner) => Job::Part(old, corner),
            Order::Set(_) | Order::End | Order::Batch(..) | Order::Stipple(_) | Order::PixelMap(..) | Order::LoadTexture(..) | Order::PutTexture(..) | Order::Mipmap(_) | Order::ColorTable(..) | Order::ColorSubTable(..)
            | Order::Prioritize(..) | Order::ListBase(_) | Order::Call(_) | Order::Calls(_) | Order::Refuse(_) | Order::Raise(_) | Order::UseProgram(_) | Order::Uniform(_) => return None,
        })
    }

    /// 渡された頂点の形 (glEnd)。glBegin の後でなければ GL_INVALID_OPERATION。
    pub(super) fn shape(context: &mut Context) -> Option<Job> {
        match context.end() {
            Ok((primitive, vertices)) => Some(Job::Shape(primitive, vertices)),
            Err(error) => {
                context.record(error);
                None
            }
        }
    }

    /// 呼び出しの時の確かめ。引数の誤りは文脈に残して `None`。
    pub(super) fn check(mut self, context: &mut Context, shared: &Shared) -> Result<Option<Job>, Refusal> {
        if context.selection.is_selecting() {
            self.selectable(context.program)?;
        }
        let passed = match &mut self {
            Job::Raster(_) | Job::Rectangle(_) | Job::Shape(..) => checked(context, |_| Ok(())),
            Job::Clear(bits) => checked(context, |_| Buffers::new(*bits).map(drop)),
            Job::Accum(..) => checked(context, |_| Ok(())),
            Job::Copy { area: [x, y, width, height], source, apart } => {
                let passed = checked(context, |_| Copy::new(Point { x: *x, y: *y }, Size { width: *width, height: *height }, *source).map(drop));
                *apart = context.framebuffers.bound(Way::Draw) != context.framebuffers.bound(Way::Read);
                // GL_STENCIL (0x1802) は、読む面と描く面の両方にステンシルが要る。
                passed.and_then(|()| stencil_kept(context, *source == 0x1802, &[Way::Read, Way::Draw]))
            }
            Job::Blit(blit) => checked(context, |_| blit.planes().map(drop)),
            Job::Pixels(picture, _) => checked(context, |context| drawn(context, *picture).map(drop))
                .and_then(|()| stencil_kept(context, picture.format == 0x1901, &[Way::Draw])),
            Job::Bits(bitmap, _) => checked(context, |_| bits_of(bitmap.size).map(drop)),
            Job::Read(reading) => checked(context, |context| read_image(context, *reading).map(drop)).and_then(|()| match read_image(context, *reading) {
                Ok(image) => match context.framebuffers.readable(shared, image.format) {
                    Ok(()) => stencil_kept(context, image.format == crate::image::PixelFormat::StencilIndex, &[Way::Read]),
                    Err(error) => {
                        context.record(error);
                        None
                    }
                },
                Err(_) => None,
            }),
            Job::Whole(new, _) => whole(context, *new)?,
            Job::Part(old, _) => part(context, shared, *old)?,
        };
        Ok(passed.map(|()| self))
    }

    /// 選択の間に扱わない仕事を止める。当たりを測っていないもの。
    fn selectable(&self, program: u32) -> Result<(), Refusal> {
        let (unmeasured, shape) = match self {
            Job::Accum(..) | Job::Blit(_) => (true, false),
            Job::Rectangle(_) | Job::Shape(..) => (false, true),
            Job::Raster(_) | Job::Clear(_) | Job::Copy { .. } | Job::Pixels(..) | Job::Bits(..) | Job::Read(_) | Job::Whole(..) | Job::Part(..) => (false, false),
        };
        if unmeasured {
            return Err(refusal(self.api(), Halt::Refused(GlCase::SelectedImage.into())));
        }
        if shape && program != 0 {
            return Err(refusal(self.api(), Halt::Refused(GlCase::SelectedProgram.into())));
        }
        Ok(())
    }

    /// 面に触れる関数の名前。
    pub(super) const fn api(&self) -> &'static str {
        match self {
            Job::Raster(_) => "glRasterPos",
            Job::Rectangle(_) => "glRect",
            Job::Shape(..) => "glEnd",
            Job::Clear(_) => "glClear",
            Job::Accum(..) => "glAccum",
            Job::Copy { .. } => "glCopyPixels",
            Job::Blit(_) => "glBlitFramebuffer",
            Job::Pixels(..) => "glDrawPixels",
            Job::Bits(..) => "glBitmap",
            Job::Read(_) => "glReadPixels",
            Job::Whole(new, _) => match new.target { Target::Line => "glCopyTexImage1D", Target::Plane => "glCopyTexImage2D" },
            Job::Part(old, _) => match old.target { Target::Line => "glCopyTexSubImage1D", Target::Plane => "glCopyTexSubImage2D" },
        }
    }
}

/// glCopyTexImage の引数の確かめ。番号の面の使い方は止める。
fn whole(context: &mut Context, NewLevel { target, word, level, internal, size }: NewLevel) -> Result<Option<()>, Refusal> {
    let api = match target { Target::Line => "glCopyTexImage1D", Target::Plane => "glCopyTexImage2D" };
    let Some(looks) = checked(context, |context| Whole::copied(target, Spot { word, level }, internal, size, context.groups.sides()).map(|whole| whole.looks)) else { return Ok(None) };
    context.colored(None, Size { width: looks.width, height: looks.height }).map_err(|halt| refusal(api, halt))?;
    Ok(Some(()))
}

/// glCopyTexSubImage の引数の確かめ。番号の面の使い方は止める。
fn part(context: &mut Context, shared: &Shared, OldLevel { target, word, level, rect }: OldLevel) -> Result<Option<()>, Refusal> {
    let api = match target { Target::Line => "glCopyTexSubImage1D", Target::Plane => "glCopyTexSubImage2D" };
    let Some(part) = checked(context, |context| context.copied_part(shared, target, word, level, rect)) else { return Ok(None) };
    context.colored(None, Size { width: part.width, height: part.height }).map_err(|halt| refusal(api, halt))?;
    Ok(Some(()))
}

/// ステンシルに触れる画素の関数 (`needed`) の、`ways` の面にステンシルがあるかの確かめ。無ければ GL_INVALID_OPERATION を残して `None`。
/// ステンシルが無いのは、ドライバーのステンシルの無い形式のウィンドウだけ。
fn stencil_kept(context: &mut Context, needed: bool, ways: &[Way]) -> Option<()> {
    let missing = needed && context.format.stencil_bits() == 0 && ways.iter().any(|&way| context.framebuffers.bound(way) == 0);
    if missing {
        context.record(GlError::InvalidOperation);
    }
    (!missing).then_some(())
}
