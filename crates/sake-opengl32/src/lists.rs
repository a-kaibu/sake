//! 表示リストの関数 (glNewList・glCallList など)。

use sake_gl::memory::{Batch, Batches, Places};
use sake_gl::error::GlError;
use sake_gl::list::{NameKind, calls};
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
use super::commands::{Do, current};
use super::orders::submit;
use super::view::view;

/// 表示リストの関数。
pub static APIS: [Api; 8] = [
    api!(Opengl32, "glCallList", Do(|(GlEnum(name),): (GlEnum,)| Order::Call(name))),
    api!(Opengl32, "glCallLists", gl_call_lists),
    api!(Opengl32, "glDeleteLists", narrow pure(view) calls::delete_lists),
    api!(Opengl32, "glEndList", narrow pure(view) calls::end_list),
    api!(Opengl32, "glGenLists", narrow pure(view) calls::gen_lists),
    api!(Opengl32, "glIsList", narrow pure(view) calls::is_list),
    api!(Opengl32, "glListBase", Do(|(GlEnum(base),): (GlEnum,)| Order::ListBase(base))),
    api!(Opengl32, "glNewList", narrow pure(view) calls::new_list),
];

/// 並びを一度に読む数。
const BATCH: u32 = 4096;

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。読めない番地は access violation
/// - 後: いつも 0。負の数は GL_INVALID_VALUE、知らない型は GL_INVALID_ENUM、他は名前ごとに、名前の基を足したリストの呼び出しを行う @test(sake::guests gllist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlInt, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_call_lists(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(count), GlEnum(kind), from): (GlInt, GlEnum, Va)) -> Result<Reply, End> {
    if count == 0 {
        return Ok(Reply::Return(0));
    }
    let given = u32::try_from(count).map_err(|_| GlError::InvalidValue).and_then(|count| Ok((count, NameKind::new(kind).ok_or(GlError::InvalidEnum)?)));
    let (count, kind) = match given {
        Ok(given) => given,
        Err(error) => return submit(ctx, Order::Calls(Err(error))),
    };
    if !current(ctx) {
        return Ok(Reply::Return(0));
    }
    match read_list(ctx, from, count, kind.size())? {
        Ok(bytes) => submit(ctx, Order::Calls(Ok(kind.names(&bytes)))),
        Err(reply) => Ok(reply),
    }
}

/// 番地 `from` の、`size` バイトずつの `count` 個の並び。大きな数でも、読める所までしか場所を取らない。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation の答え
/// - 後: 並びのバイト @test(sake::guests gllist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va, u32, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(super) fn read_list(ctx: &mut Ctx<'_, '_, Opengl32>, from: Va, count: u32, size: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let (process, mut list) = (ctx.process(), Vec::new());
    let places = Places { start: from.get(), stride: size };
    for Batch { start, count: len } in (Batches { count, size: BATCH }).split() {
        let bytes = read_vec(process, ctx.env(), Va::new(places.at(start)), index(places.length(len))).or_fault()?;
        match ctx.or_raise(bytes) {
            Ok(bytes) => list.extend(bytes),
            Err(reply) => return Ok(Err(reply)),
        }
    }
    Ok(Ok(list))
}
