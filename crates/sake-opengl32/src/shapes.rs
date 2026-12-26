//! 形を描く関数 (glVertex・glEnd・glRect) と、ラスタの位置と、多角形の模様。

use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_gl::context::Context;
use sake_gl::names::Primitive;
use sake_gl::image::{Image, Packing, PixelFormat};
use sake_gl::number::{index, word};
use sake_gl::order::Order;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::Layout;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;

use super::Opengl32;
use super::cases::Opengl32Case;
use super::commands::{Behind, Do, current};
use super::orders::{submit, taken};
use super::contexts::Stage;
use super::images::{Bits, Pixels, bytes_of, place, write_bits};
use super::paint::{Touch, checked, fitted, on_surface};
use super::query::ask;

/// 形を描く関数。
pub static APIS: [Api; 59] = [
    api!(Opengl32, "glEnd", Do(|(): ()| Order::End)),
    api!(Opengl32, "glGetPolygonStipple", gl_get_polygon_stipple),
    api!(Opengl32, "glPolygonStipple", gl_polygon_stipple),
    api!(Opengl32, "glRasterPos2d", Do(|place: [f64; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2dv", Behind(|place: [f64; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2f", Do(|place: [f32; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2fv", Behind(|place: [f32; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2i", Do(|place: [i32; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2iv", Behind(|place: [i32; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2s", Do(|place: [i16; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2sv", Behind(|place: [i16; 2]| Order::RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos3d", Do(|place: [f64; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3dv", Behind(|place: [f64; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3f", Do(|place: [f32; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3fv", Behind(|place: [f32; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3i", Do(|place: [i32; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3iv", Behind(|place: [i32; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3s", Do(|place: [i16; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3sv", Behind(|place: [i16; 3]| Order::RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos4d", Do(|place: [f64; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4dv", Behind(|place: [f64; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4f", Do(|place: [f32; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4fv", Behind(|place: [f32; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4i", Do(|place: [i32; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4iv", Behind(|place: [i32; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4s", Do(|place: [i16; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4sv", Behind(|place: [i16; 4]| Order::RasterAt(at4(place)))),
    api!(Opengl32, "glRectd", Do(|[left, bottom, right, top]: [f64; 4]| rectangle([left, bottom], [right, top]))),
    api!(Opengl32, "glRectdv", rectangle_behind::<f64>),
    api!(Opengl32, "glRectf", Do(|[left, bottom, right, top]: [f32; 4]| rectangle([left, bottom], [right, top]))),
    api!(Opengl32, "glRectfv", rectangle_behind::<f32>),
    api!(Opengl32, "glRecti", Do(|[left, bottom, right, top]: [i32; 4]| rectangle([left, bottom], [right, top]))),
    api!(Opengl32, "glRectiv", rectangle_behind::<i32>),
    api!(Opengl32, "glRects", Do(|[left, bottom, right, top]: [i16; 4]| rectangle([left, bottom], [right, top]))),
    api!(Opengl32, "glRectsv", rectangle_behind::<i16>),
    api!(Opengl32, "glVertex2d", Do(|place: [f64; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2dv", Behind(|place: [f64; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2f", Do(|place: [f32; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2fv", Behind(|place: [f32; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2i", Do(|place: [i32; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2iv", Behind(|place: [i32; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2s", Do(|place: [i16; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2sv", Behind(|place: [i16; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex3d", Do(|place: [f64; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3dv", Behind(|place: [f64; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3f", Do(|place: [f32; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3fv", Behind(|place: [f32; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3i", Do(|place: [i32; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3iv", Behind(|place: [i32; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3s", Do(|place: [i16; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3sv", Behind(|place: [i16; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex4d", Do(|place: [f64; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4dv", Behind(|place: [f64; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4f", Do(|place: [f32; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4fv", Behind(|place: [f32; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4i", Do(|place: [i32; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4iv", Behind(|place: [i32; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4s", Do(|place: [i16; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4sv", Behind(|place: [i16; 4]| Command::Vertex(at4(place)))),
];

/// 平らな位置。
///
/// # 契約
/// - 後: z が 0 で w が 1 の位置 @test(sake::guests gldraw::the_default_host_matches_windows)
fn at2<T: Component>([x, y]: [T; 2]) -> [f32; 4] {
    [x.number(), y.number(), 0.0, 1.0]
}

/// 位置。
///
/// # 契約
/// - 後: w が 1 の位置 @test(sake::guests gldraw::the_default_host_matches_windows)
fn at3<T: Component>([x, y, z]: [T; 3]) -> [f32; 4] {
    [x.number(), y.number(), z.number(), 1.0]
}

/// 四つの成分の位置。
///
/// # 契約
/// - 後: 同じ値の位置 @test(sake::guests gldraw::the_default_host_matches_windows)
fn at4<T: Component>(place: [T; 4]) -> [f32; 4] {
    place.map(Component::number)
}

/// 向かい合う角の矩形。
///
/// # 契約
/// - 後: 倍率を掛けない座標 @test(sake::guests gldraw::the_default_host_matches_windows)
fn rectangle<T: Component>(from: [T; 2], to: [T; 2]) -> Order {
    Order::Rectangle([from, to].map(|corner| corner.map(Component::number)))
}

/// ラスタの位置を `place` にする (glRasterPos)。
///
/// # 契約
/// - 後: いつも 0。面の今の高さで窓の座標が決まる @test(sake::guests gldraw::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [f32; 4]) -> Reply)]
pub(super) fn raster_at(ctx: &mut Ctx<'_, '_, Opengl32>, place: [f32; 4]) -> Reply {
    let thread = ctx.thread();
    if checked(ctx, |_| Ok(())).is_some() && fitted(ctx).is_some() && let Some(Stage { context, frame, .. }) = ctx.dll_mut().stage(thread) {
        let (_, height) = frame.size();
        context.move_raster(place, height);
    }
    Reply::Return(0)
}

/// 向かい合う角 `from` と `to` の矩形を描く (glRect)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0 @test(sake::guests gldraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [[f32; 2]; 2]) -> Result<Reply, End>)]
pub(super) fn draw_rectangle(ctx: &mut Ctx<'_, '_, Opengl32>, [from, to]: [[f32; 2]; 2]) -> Result<Reply, End> {
    if checked(ctx, |_| Ok(())).is_some() {
        worn(ctx, "glRect", Primitive::Quads, |Stage { context, shared, frame }| context.rectangle(shared, frame, from, to))?;
    }
    Ok(Reply::Return(0))
}

/// テクスチャの状態を確かめて、形 `primitive` を描く。
///
/// # 契約
/// - 拒む: [`Context::wears`] でない状態なら [`Opengl32Case::TexturedShapes`]、描く先の画素を読み書きできなければ `End`
/// - 後: `draw` の描いた面が描く先に出る @test(sake::guests gltexdraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
fn worn(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, primitive: Primitive, draw: impl FnOnce(Stage<'_>)) -> Result<(), End> {
    let refused = on_surface(ctx, api, Touch::Draw, |stage| {
        let known = stage.context.wears(stage.shared, primitive);
        if known {
            draw(stage);
        }
        !known
    })?;
    if refused == Some(true) { Err(unsupported(api, Opengl32Case::TexturedShapes)) } else { Ok(()) }
}

/// 二つの番地の角の矩形を描く (glRect の v の形)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。読めない角は access violation
/// - 後: いつも 0。文脈が無ければ何も読まない @test(sake::guests gldraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (Va, Va)) -> Result<Reply, End>)]
fn rectangle_behind<T: Component>(ctx: &mut Ctx<'_, '_, Opengl32>, (from, to): (Va, Va)) -> Result<Reply, End>
where
    [T; 2]: Layout,
{
    if !current(ctx) {
        return Ok(Reply::Return(0));
    }
    let from = match ctx.read_or_raise::<[T; 2]>(from)? {
        Ok(from) => from,
        Err(reply) => return Ok(reply),
    };
    match ctx.read_or_raise::<[T; 2]>(to)? {
        Ok(to) => submit(ctx, rectangle(from, to)),
        Err(reply) => Ok(reply),
    }
}

/// 渡された頂点の形を描く (glEnd)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。glBegin の後でなければ GL_INVALID_OPERATION、他は渡された頂点の形を描く @test(sake::guests gldraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
pub(super) fn end_shape(ctx: &mut Ctx<'_, '_, Opengl32>) -> Result<Reply, End> {
    if let Some((primitive, vertices)) = ask(ctx, Context::end) {
        if vertices.is_empty() {
            on_surface(ctx, "glEnd", Touch::Draw, |Stage { context, shared, frame }| context.draw(shared, frame, primitive, &vertices))?;
        } else {
            worn(ctx, "glEnd", primitive, |Stage { context, shared, frame }| context.draw(shared, frame, primitive, &vertices))?;
        }
    }
    Ok(Reply::Return(0))
}

/// 多角形の模様の、一ビットずつの画像。
const PATTERN: Image = Image { width: 32, height: 32, format: PixelFormat::ColorIndex, packing: Packing::Bits };

/// # 契約
/// - 拒む: 読めない模様は access violation
/// - 後: いつも 0。glPixelStore の並びの 32x32 のビットを、多角形の模様にする @test(sake::guests gldraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
fn gl_polygon_stipple(ctx: &mut Ctx<'_, '_, Opengl32>, (from,): (Va,)) -> Result<Reply, End> {
    let Some(store) = taken(ctx, |context| Ok(context.unpack))? else { return Ok(Reply::Return(0)) };
    let from = Pixels::Guest(store, from);
    let mut pattern = [0u32; 32];
    for (row, bits) in (0..).zip(&mut pattern) {
        let piece = PATTERN.piece(&store, row, 0, 32);
        let (bytes, stopped) = bytes_of(ctx, &from, &piece, 1)?;
        if let Some(reply) = stopped {
            return Ok(reply);
        }
        for (x, at) in (0..32u8).zip(usize::from(piece.bit)..) {
            let lit = bytes.get(at / 8).is_some_and(|byte| byte & store.bit(at) != 0);
            *bits |= u32::from(lit) << (x & 31);
        }
    }
    submit(ctx, Order::Stipple(pattern))
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。多角形の模様を glPixelStore の並びで書き、模様の外のビットは残す @test(sake::guests gldraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn gl_get_polygon_stipple(ctx: &mut Ctx<'_, '_, Opengl32>, (out,): (Va,)) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let Some((store, pattern)) = checked(ctx, |context| Ok((context.pack, context.groups.stipple))) else { return done };
    for (row, bits) in (0..).zip(pattern) {
        let piece = PATTERN.piece(&store, row, 0, 32);
        let mut row = vec![Bits { value: 0, kept: u8::MAX }; index(word(piece.len))];
        for (x, at) in (0..32u8).zip(usize::from(piece.bit)..) {
            if let Some(Bits { value, kept }) = row.get_mut(at / 8) {
                let mask = store.bit(at);
                *kept &= !mask;
                *value |= if bits >> (x & 31) & 1 == 0 { 0 } else { mask };
            }
        }
        if let Some(reply) = write_bits(ctx, place(out, &piece), row)? {
            return Ok(reply);
        }
    }
    done
}
