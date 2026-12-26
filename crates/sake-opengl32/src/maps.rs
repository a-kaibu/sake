//! 画素の値の表の関数 (glPixelMap・glGetPixelMap)。型の違う形は、表の値の型 ([`Entry`]) だけが違う。

use sake_gl::memory::Places;
use sake_num::{Absent, OrAbsent};
use sake_gl::error::GlError;
use sake_gl::maps::{Entry, MapName};
use sake_gl::number::index;
use sake_gl::order::Order;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{Guest, read_vec};
use sake::win::api::{Api, api};
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::Ctx;

use super::Opengl32;
use super::images::write_part;
use super::commands::current;
use super::orders::submit;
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
/// - 後: いつも 0。名前と数の誤りは [`MapName::sized`]、他は表が渡した値になる。触れられない番地は、後ろの値から調べる @test(sake::guests glfault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる。表は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlInt, Va)) -> Result<Reply, End>)]
fn pixel_map<T: Entry>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name), GlInt(count), from): (GlEnum, GlInt, Va)) -> Result<Reply, End> {
    let (name, count) = match MapName::sized(name, count) {
        Ok(sized) => sized,
        // 負の数は値を読む前に分かり、他の誤りは行うときに確かめる。
        Err(error) => return submit(ctx, if count < 0 { Order::Raise(error) } else { Order::Refuse(error) }),
    };
    if !current(ctx) {
        return Ok(Reply::Return(0));
    }
    let process = ctx.process();
    let bytes = match read_vec(process, ctx.env(), from, index(Places { start: from.get(), stride: T::SIZE }.length(count))).or_fault()? {
        Ok(bytes) => bytes,
        Err(mut fault) => {
            // Windows は後ろの値から読む。
            for place in (0..count).rev() {
                let start = Va::new(Places { start: from.get(), stride: T::SIZE }.at(place));
                if let Err(first) = read_vec(process, ctx.env(), start, index(T::SIZE)).or_fault()? {
                    fault = first;
                    break;
                }
            }
            return Ok(Reply::after(ctx.or_raise(Err::<(), _>(fault)), Reply::Return(0)));
        }
    };
    submit(ctx, Order::PixelMap(name, T::table(&bytes)))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`。書けない番地は access violation
/// - 後: いつも 0。知らない名前は GL_INVALID_ENUM、他は表の値を型に合わせて書く。触れられない番地があれば、その前の値までを書く @test(sake::guests glfault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn get_pixel_map<T: Entry>(ctx: &mut Ctx<'_, '_, Opengl32>, (name, to): (GlEnum, Va)) -> Result<Reply, End> {
    let Some(values) = checked(ctx, |context| MapName::new(name.0).map(|name| context.maps.get::<T>(name)).ok_or(GlError::InvalidEnum)) else { return Ok(Reply::Return(0)) };
    let mut bytes = Vec::new();
    for value in values {
        value.put(&mut bytes);
    }
    Ok(write_part(ctx, to, &bytes, T::SIZE)?.absent(Absent::NotFound, Reply::Return(0)))
}
