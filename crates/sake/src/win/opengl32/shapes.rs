//! 形を描く関数 (glVertex・glEnd・glRect) と、ラスタの位置と、多角形の模様。

use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_gl::context::Context;
use sake_gl::error::GlError;
use sake_gl::image::{Image, Packing, PixelFormat};
use sake_gl::number::{index, word};

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::Layout;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;

use super::Opengl32;
use super::commands::{Behind, Do, Run, current};
use super::images::{Bits, bytes_of, place, write_bits};
use super::paint::{Touch, checked, fitted, on_surface};
use super::query::ask;

/// 形を描く関数。
pub static APIS: [Api; 59] = [
    api!(Opengl32, "glEnd", gl_end),
    api!(Opengl32, "glGetPolygonStipple", gl_get_polygon_stipple),
    api!(Opengl32, "glPolygonStipple", gl_polygon_stipple),
    api!(Opengl32, "glRasterPos2d", Do(|place: [f64; 2]| RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2dv", Behind(|place: [f64; 2]| RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2f", Do(|(x, y): (f32, f32)| RasterAt(at2([x, y])))),
    api!(Opengl32, "glRasterPos2fv", Behind(|place: [f32; 2]| RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2i", Do(|(x, y): (i32, i32)| RasterAt(at2([x, y])))),
    api!(Opengl32, "glRasterPos2iv", Behind(|place: [i32; 2]| RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos2s", Do(|(x, y): (i16, i16)| RasterAt(at2([x, y])))),
    api!(Opengl32, "glRasterPos2sv", Behind(|place: [i16; 2]| RasterAt(at2(place)))),
    api!(Opengl32, "glRasterPos3d", Do(|place: [f64; 3]| RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3dv", Behind(|place: [f64; 3]| RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3f", Do(|(x, y, z): (f32, f32, f32)| RasterAt(at3([x, y, z])))),
    api!(Opengl32, "glRasterPos3fv", Behind(|place: [f32; 3]| RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3i", Do(|(x, y, z): (i32, i32, i32)| RasterAt(at3([x, y, z])))),
    api!(Opengl32, "glRasterPos3iv", Behind(|place: [i32; 3]| RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos3s", Do(|(x, y, z): (i16, i16, i16)| RasterAt(at3([x, y, z])))),
    api!(Opengl32, "glRasterPos3sv", Behind(|place: [i16; 3]| RasterAt(at3(place)))),
    api!(Opengl32, "glRasterPos4d", Do(|place: [f64; 4]| RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4dv", Behind(|place: [f64; 4]| RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4f", Do(|(x, y, z, w): (f32, f32, f32, f32)| RasterAt(at4([x, y, z, w])))),
    api!(Opengl32, "glRasterPos4fv", Behind(|place: [f32; 4]| RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4i", Do(|(x, y, z, w): (i32, i32, i32, i32)| RasterAt(at4([x, y, z, w])))),
    api!(Opengl32, "glRasterPos4iv", Behind(|place: [i32; 4]| RasterAt(at4(place)))),
    api!(Opengl32, "glRasterPos4s", Do(|(x, y, z, w): (i16, i16, i16, i16)| RasterAt(at4([x, y, z, w])))),
    api!(Opengl32, "glRasterPos4sv", Behind(|place: [i16; 4]| RasterAt(at4(place)))),
    api!(Opengl32, "glRectd", Do(|[left, bottom, right, top]: [f64; 4]| Rectangle::new([left, bottom], [right, top]))),
    api!(Opengl32, "glRectdv", rectangle_behind::<f64>),
    api!(Opengl32, "glRectf", Do(|(left, bottom, right, top): (f32, f32, f32, f32)| Rectangle::new([left, bottom], [right, top]))),
    api!(Opengl32, "glRectfv", rectangle_behind::<f32>),
    api!(Opengl32, "glRecti", Do(|(left, bottom, right, top): (i32, i32, i32, i32)| Rectangle::new([left, bottom], [right, top]))),
    api!(Opengl32, "glRectiv", rectangle_behind::<i32>),
    api!(Opengl32, "glRects", Do(|(left, bottom, right, top): (i16, i16, i16, i16)| Rectangle::new([left, bottom], [right, top]))),
    api!(Opengl32, "glRectsv", rectangle_behind::<i16>),
    api!(Opengl32, "glVertex2d", Do(|place: [f64; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2dv", Behind(|place: [f64; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2f", Do(|(x, y): (f32, f32)| Command::Vertex(at2([x, y])))),
    api!(Opengl32, "glVertex2fv", Behind(|place: [f32; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2i", Do(|(x, y): (i32, i32)| Command::Vertex(at2([x, y])))),
    api!(Opengl32, "glVertex2iv", Behind(|place: [i32; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex2s", Do(|(x, y): (i16, i16)| Command::Vertex(at2([x, y])))),
    api!(Opengl32, "glVertex2sv", Behind(|place: [i16; 2]| Command::Vertex(at2(place)))),
    api!(Opengl32, "glVertex3d", Do(|place: [f64; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3dv", Behind(|place: [f64; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3f", Do(|(x, y, z): (f32, f32, f32)| Command::Vertex(at3([x, y, z])))),
    api!(Opengl32, "glVertex3fv", Behind(|place: [f32; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3i", Do(|(x, y, z): (i32, i32, i32)| Command::Vertex(at3([x, y, z])))),
    api!(Opengl32, "glVertex3iv", Behind(|place: [i32; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex3s", Do(|(x, y, z): (i16, i16, i16)| Command::Vertex(at3([x, y, z])))),
    api!(Opengl32, "glVertex3sv", Behind(|place: [i16; 3]| Command::Vertex(at3(place)))),
    api!(Opengl32, "glVertex4d", Do(|place: [f64; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4dv", Behind(|place: [f64; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4f", Do(|(x, y, z, w): (f32, f32, f32, f32)| Command::Vertex(at4([x, y, z, w])))),
    api!(Opengl32, "glVertex4fv", Behind(|place: [f32; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4i", Do(|(x, y, z, w): (i32, i32, i32, i32)| Command::Vertex(at4([x, y, z, w])))),
    api!(Opengl32, "glVertex4iv", Behind(|place: [i32; 4]| Command::Vertex(at4(place)))),
    api!(Opengl32, "glVertex4s", Do(|(x, y, z, w): (i16, i16, i16, i16)| Command::Vertex(at4([x, y, z, w])))),
    api!(Opengl32, "glVertex4sv", Behind(|place: [i16; 4]| Command::Vertex(at4(place)))),
];

/// 平らな位置。
///
/// # 契約
/// - 後: z が 0 で w が 1 の位置 @test(sake::guests gldraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn<T>([T; 2]) -> [f32; 4])]
fn at2<T: Component>([x, y]: [T; 2]) -> [f32; 4] {
    [x.number(), y.number(), 0.0, 1.0]
}

/// 位置。
///
/// # 契約
/// - 後: w が 1 の位置 @test(sake::guests gldraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn<T>([T; 3]) -> [f32; 4])]
fn at3<T: Component>([x, y, z]: [T; 3]) -> [f32; 4] {
    [x.number(), y.number(), z.number(), 1.0]
}

/// 四つの成分の位置。
///
/// # 契約
/// - 後: 同じ値の位置 @test(sake::guests gldraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn<T>([T; 4]) -> [f32; 4])]
fn at4<T: Component>(place: [T; 4]) -> [f32; 4] {
    place.map(Component::number)
}

/// glRasterPos の位置。
struct RasterAt([f32; 4]);

impl Run for RasterAt {
    fn run(self, ctx: &mut Ctx<'_, '_, Opengl32>) -> Result<Reply, End> {
        let (RasterAt(place), thread) = (self, ctx.thread());
        if checked(ctx, |_| Ok(())).is_some() && fitted(ctx).is_some() && let Some((context, frame)) = ctx.dll_mut().stage(thread) {
            let (_, height) = frame.size();
            context.move_raster(place, height);
        }
        Ok(Reply::Return(0))
    }
}

/// glRect の、向かい合う角。
struct Rectangle([[f32; 2]; 2]);

impl Rectangle {
    /// 向かい合う角の矩形。
    ///
    /// # 契約
    /// - 後: 倍率を掛けない座標 @test(sake::guests gldraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    #[flux_rs::spec(fn<T>([T; 2], [T; 2]) -> Rectangle)]
    fn new<T: Component>(from: [T; 2], to: [T; 2]) -> Rectangle {
        Rectangle([from, to].map(|corner| corner.map(Component::number)))
    }
}

impl Run for Rectangle {
    fn run(self, ctx: &mut Ctx<'_, '_, Opengl32>) -> Result<Reply, End> {
        let Rectangle([from, to]) = self;
        if checked(ctx, |_| Ok(())).is_some() {
            on_surface(ctx, "glRect", Touch::Draw, |context, frame| context.rectangle(frame, from, to))?;
        }
        Ok(Reply::Return(0))
    }
}

/// 二つの番地の角の矩形を描く (glRect の v の形)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。読めない角は access violation
/// - 後: いつも 0。文脈が無ければ何も読まない @test(sake::guests gldraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
        Ok(to) => Rectangle::new(from, to).run(ctx),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。glBegin の後でなければ GL_INVALID_OPERATION、他は渡された頂点の形を描く @test(sake::guests gldraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
fn gl_end(ctx: &mut Ctx<'_, '_, Opengl32>, (): ()) -> Result<Reply, End> {
    if let Some((primitive, vertices)) = ask(ctx, Context::end) {
        on_surface(ctx, "glEnd", Touch::Draw, |context, frame| context.draw(frame, primitive, &vertices))?;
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
    let done = Ok(Reply::Return(0));
    let Some(store) = checked(ctx, |context| Ok(context.unpack)) else { return done };
    let mut pattern = [0u32; 32];
    for (row, bits) in (0..).zip(&mut pattern) {
        let piece = PATTERN.piece(&store, row, 0, 32);
        let (bytes, stopped) = bytes_of(ctx, from, &piece, 1)?;
        if let Some(reply) = stopped {
            return Ok(reply);
        }
        for (x, at) in (0..32u8).zip(usize::from(piece.bit)..) {
            let lit = bytes.get(at / 8).is_some_and(|byte| byte & store.bit(at) != 0);
            *bits |= u32::from(lit) << (x & 31);
        }
    }
    ask(ctx, |context| {
        context.groups.stipple = pattern;
        Ok::<(), GlError>(())
    });
    done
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
