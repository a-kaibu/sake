//! フレームバッファーへ描く: 付けた画像から面を作り、描いてから画像へ戻す。描く間だけ、文脈の形式と描く面と、無い面の検査を
//! 差し替える。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};

use super::renderbuffer::Renderbuffer;
use super::status::Status;
use super::{Attach, Framebuffer, Way};
use crate::context::Context;
use crate::enable::Cap;
use crate::error::GlError;
use crate::frame::{Frame, Images, OFFSCREEN};
use crate::light::Scales;
use crate::names::Side;
use crate::number::index;
use crate::shared::Shared;
use crate::texture::level::{At, Offered, byte};

/// 色の画像を持たない成分のある画素の値。
const BLANK: [u8; 4] = [0, 0, 0, u8::MAX];

/// 側 `way` に結んでいるフレームバッファーの面に `draw` を行う。呼ぶ前に、結んでいることを確かめる。
///
/// # 契約
/// - 拒む: 描ける形でなければ GL_INVALID_FRAMEBUFFER_OPERATION を残して `None`
/// - 後: 付けた画像の重なる大きさの面に描き、付けた画像へ戻す。無い奥行きとステンシルの検査は切れているものとする。色を選んでいない
///   (GL_NONE) か色の画像が無ければ色を書かない @test(sake-gl framebuffer::tests::drawing_lands_in_the_attached_images) @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn render<R>(context: &mut Context, shared: &mut Shared, way: Way, draw: impl FnOnce(&mut Context, &mut Shared, &mut Frame) -> R) -> Option<R> {
    let held = *context.framebuffers.current(way)?;
    if held.status(shared) != Status::Complete {
        context.record(GlError::InvalidFramebufferOperation);
        return None;
    }
    let size = held.extent(shared);
    let mut frame = Frame::offscreen(size, &load(&held, shared, size));
    let saved = (context.format, context.groups.color.draw, context.groups.read, context.groups.enables);
    context.format = OFFSCREEN;
    let color = |chosen: bool| if chosen && held.color != Attach::Nothing { Side::Front } else { Side::None };
    context.groups.color.draw = color(held.draws);
    context.groups.read = color(held.reads);
    for (image, cap) in [(held.depth, Cap::DepthTest), (held.stencil, Cap::StencilTest)] {
        if image == Attach::Nothing {
            context.groups.enables.set(cap, false);
        }
    }
    let done = draw(context, shared, &mut frame);
    let (format, drawn, read, enables) = saved;
    context.format = format;
    context.groups.color.draw = drawn;
    context.groups.read = read;
    context.groups.enables = enables;
    keep(&held, shared, size, &frame.images());
    Some(done)
}

/// 画素の位置を下の行から並べたもの。
fn places([width, height]: [u32; 2]) -> impl Iterator<Item = At> {
    (0..height).flat_map(move |row| (0..width).map(move |column| At { column, row }))
}

/// 大きさ `[wide, _]` の画像の `at` の番号。
const fn place(At { column, row }: At, wide: u32) -> usize {
    index(row).saturating_mul(index(wide)).saturating_add(index(column))
}

/// 付けた画像の、左下の `size` の中身。
fn load(held: &Framebuffer, shared: &Shared, size: [u32; 2]) -> Images {
    let color = match held.color {
        Attach::Nothing => Vec::new(),
        Attach::Renderbuffer(name) => match shared.renderbuffers.get(name) {
            Some(from) => places(size).map(|at| from.color.get(place(at, from.width)).copied().absent(Absent::PastEnd, BLANK)).collect(),
            None => Vec::new(),
        },
        Attach::Texture { key, level, .. } => match shared.textures.get(key).and_then(|object| object.level(index(level))) {
            Some(from) => places(size).map(|at| from.texel(at).map(|color| color.map(byte)).absent(Absent::PastEnd, BLANK)).collect(),
            None => Vec::new(),
        },
    };
    let depth = taken(shared, held.depth, size, |from| &from.depth);
    let stencil = taken(shared, held.stencil, size, |from| &from.stencil);
    Images { color, depth, stencil }
}

/// 所に付けたレンダーバッファーの、`part` が指す値の左下の `size`。付いていなければ空。
fn taken<T: Copy>(shared: &Shared, image: Attach, size: [u32; 2], part: fn(&Renderbuffer) -> &[T]) -> Vec<T> {
    let held = match image {
        Attach::Renderbuffer(name) => shared.renderbuffers.get(name),
        Attach::Nothing | Attach::Texture { .. } => None,
    };
    match held {
        Some(from) => places(size).filter_map(|at| part(from).get(place(at, from.width)).copied()).collect(),
        None => Vec::new(),
    }
}

/// 描いた面の中身 `images` を、付けた画像の左下の `size` へ戻す。
fn keep(held: &Framebuffer, shared: &mut Shared, size: [u32; 2], images: &Images) {
    let [width, _] = size;
    match held.color {
        Attach::Nothing => {}
        Attach::Renderbuffer(name) => {
            if let Some(to) = shared.renderbuffers.get_mut(name) {
                for (at, &color) in places(size).zip(&images.color) {
                    let spot = place(at, to.width);
                    if let Some(held) = to.color.get_mut(spot) {
                        *held = color;
                    }
                }
            }
        }
        Attach::Texture { key, level, .. } => {
            if let Some(to) = shared.textures.get_mut(key).and_then(|object| object.level_mut(index(level))) {
                for (row, line) in (0..).zip(images.color.chunks(index(width).max(1))) {
                    let colors: Vec<[f32; 4]> = line.iter().map(|color| color.map(|part| f32::from(part) / 255.0)).collect();
                    to.put(At { column: 0, row }, &colors, Offered { scales: Scales::EIGHT, plain: None });
                }
            }
        }
    }
    let [deep, marked] = [held.depth, held.stencil].map(|image| match image {
        Attach::Renderbuffer(name) => Some(name),
        Attach::Nothing | Attach::Texture { .. } => None,
    });
    if let Some(to) = deep.and_then(|name| shared.renderbuffers.get_mut(name)) {
        for (at, &value) in places(size).zip(&images.depth) {
            let spot = place(at, to.width);
            if let Some(held) = to.depth.get_mut(spot) {
                *held = value;
            }
        }
    }
    if let Some(to) = marked.and_then(|name| shared.renderbuffers.get_mut(name)) {
        for (at, &value) in places(size).zip(&images.stencil) {
            let spot = place(at, to.width);
            if let Some(held) = to.stencil.get_mut(spot) {
                *held = value;
            }
        }
    }
}

/// 結んでいるフレームバッファーの描ける大きさの、中身の無い面。画素に触れない関数 (glRasterPos など) が、描く先の大きさを知る。
///
/// # 契約
/// - 拒む: ウィンドウを結んでいれば `None`
/// - 後: 付けた画像の重なる大きさ @test(sake-gl framebuffer::tests::drawing_lands_in_the_attached_images)
#[must_use]
pub fn blank(context: &Context, shared: &Shared) -> Option<Frame> {
    let [width, height] = context.framebuffers.current(Way::Draw)?.extent(shared);
    Some(Frame::new(OFFSCREEN, Size { width, height }))
}
