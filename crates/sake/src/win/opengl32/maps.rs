//! 画素の値の表の関数 (glPixelMap・glGetPixelMap)。型の違う形は、表の値の型 ([`Entry`]) だけが違う。

use sake_gl::error::GlError;
use sake_gl::maps::{Entry, MapName};
use sake_gl::number::index;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{Guest, read_vec};
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;

use super::Opengl32;
use super::paint::checked;

/// 画素の値の表の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "glGetPixelMapfv", get_pixel_map::<f32>),
    api!(Opengl32, "glGetPixelMapuiv", get_pixel_map::<u32>),
    api!(Opengl32, "glGetPixelMapusv", get_pixel_map::<u16>),
    api!(Opengl32, "glPixelMapfv", pixel_map::<f32>),
    api!(Opengl32, "glPixelMapuiv", pixel_map::<u32>),
    api!(Opengl32, "glPixelMapusv", pixel_map::<u16>),
];

/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation
/// - 後: いつも 0。名前と数の誤りは [`MapName::sized`]、他は表が渡した値になる @test(sake::guests glshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる。表は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (u32, i32, Va)) -> Result<Reply, End>)]
fn pixel_map<T: Entry>(ctx: &mut Ctx<'_, '_, Opengl32>, (name, count, from): (u32, i32, Va)) -> Result<Reply, End> {
    let Some((name, count)) = checked(ctx, |_| MapName::sized(name, count)) else { return Ok(Reply::Return(0)) };
    let at = ctx.at();
    let (process, thread) = (ctx.process(), ctx.thread());
    let bytes = match read_vec(process, ctx.env(), from, index(count.saturating_mul(T::SIZE))).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    if let Some(context) = ctx.dll_mut().current_state(thread) {
        context.maps.set(name, &T::list(&bytes));
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`。書けない番地は access violation
/// - 後: いつも 0。知らない名前は GL_INVALID_ENUM、他は表の値を型に合わせて書く @test(sake::guests glshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (u32, Va)) -> Result<Reply, End>)]
fn get_pixel_map<T: Entry>(ctx: &mut Ctx<'_, '_, Opengl32>, (name, to): (u32, Va)) -> Result<Reply, End> {
    let Some(values) = checked(ctx, |context| MapName::new(name).map(|name| context.maps.get::<T>(name)).ok_or(GlError::InvalidEnum)) else { return Ok(Reply::Return(0)) };
    let mut bytes = Vec::new();
    for value in values {
        value.put(&mut bytes);
    }
    Ok(match ctx.write_or_raise(to, &bytes)? {
        Ok(()) => Reply::Return(0),
        Err(reply) => reply,
    })
}
