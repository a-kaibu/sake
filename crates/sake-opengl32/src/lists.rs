//! 表示リストの関数 (glNewList・glCallList など)。

use sake_gl::memory::{Batch, Batches, Places};
use sake_num::{Absent, OrAbsent};
use sake_gl::error::GlError;
use sake_gl::list::{Asked, NameKind, Names};
use sake_gl::number::index;
use sake_gl::order::Order;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{Guest, read_vec};
use sake::win::api::{Api, api, unsupported};
use crate::cases::Opengl32Case;
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::Ctx;

use super::Opengl32;
use super::commands::{Do, current};
use super::orders::submit;
use super::query::ask_both;

/// 表示リストの関数。
pub static APIS: [Api; 8] = [
    api!(Opengl32, "glCallList", Do(|(GlEnum(name),): (GlEnum,)| Order::Call(name))),
    api!(Opengl32, "glCallLists", gl_call_lists),
    api!(Opengl32, "glDeleteLists", gl_delete_lists),
    api!(Opengl32, "glEndList", gl_end_list),
    api!(Opengl32, "glGenLists", gl_gen_lists),
    api!(Opengl32, "glIsList", gl_is_list),
    api!(Opengl32, "glListBase", Do(|(GlEnum(base),): (GlEnum,)| Order::ListBase(base))),
    api!(Opengl32, "glNewList", gl_new_list),
];

/// 並びを一度に読む数。
const BATCH: u32 = 4096;

/// # 契約
/// - 拒む: なし
/// - 後: いつも 0。[`sake_gl::context::Context::new_list`] @test(sake::guests gllist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 起きない (答えは値だけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum)) -> Result<Reply, End>)]
fn gl_new_list(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name), GlEnum(making)): (GlEnum, GlEnum)) -> Result<Reply, End> {
    ask_both(ctx, |context, _| context.new_list(Asked { name, making }));
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: なし
/// - 後: いつも 0。[`sake_gl::context::Context::end_list`] @test(sake::guests gllist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 起きない (答えは値だけ)
fn gl_end_list(ctx: &mut Ctx<'_, '_, Opengl32>, (): ()) -> Result<Reply, End> {
    ask_both(ctx, sake_gl::context::Context::end_list);
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: なし
/// - 後: 続いた空のリストの初めの名前。負の数は GL_INVALID_VALUE で 0、0 個と、続いた空きの無い数は 0 @test(sake::guests gllist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 起きない (答えは値だけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlInt,)) -> Result<Reply, End>)]
fn gl_gen_lists(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(count),): (GlInt,)) -> Result<Reply, End> {
    let first = ask_both(ctx, |context, shared| {
        context.outside()?;
        let count = u32::try_from(count).map_err(|_| GlError::InvalidValue)?;
        Ok(shared.lists.reserve(count))
    });
    Ok(Reply::Return(first.flatten().absent(Absent::Declined, 0)))
}

/// # 契約
/// - 拒む: なし
/// - 後: リストのある名前なら 1、無ければ 0 @test(sake::guests gllist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 起きない (答えは値だけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn gl_is_list(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name),): (GlEnum,)) -> Result<Reply, End> {
    let is_known = ask_both(ctx, |context, shared| context.outside().map(|()| shared.lists.orders(name).is_some()));
    Ok(Reply::Return(u32::from(is_known.absent(Absent::Declined, false))))
}

/// # 契約
/// - 拒む: 名前 0xffffffff のリストを消す使い方は、Windows が落ちるので `Unsupported`
/// - 後: いつも 0。負の数は GL_INVALID_VALUE、他は 32 ビットで回る続きの名前のリストを消す @test(sake::guests gllist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 断る使い方で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt)) -> Result<Reply, End>)]
fn gl_delete_lists(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(first), GlInt(count)): (GlEnum, GlInt)) -> Result<Reply, End> {
    let is_deleted = ask_both(ctx, |context, shared| {
        context.outside()?;
        let count = u32::try_from(count).map_err(|_| GlError::InvalidValue)?;
        let crashes = shared.lists.reaches_the_last(Names { first, count });
        if !crashes {
            shared.lists.delete(Names { first, count });
        }
        Ok(!crashes)
    });
    if is_deleted == Some(false) { Err(unsupported("glDeleteLists", Opengl32Case::LastList)) } else { Ok(Reply::Return(0)) }
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。読めない番地は access violation
/// - 後: いつも 0。負の数は GL_INVALID_VALUE、知らない型は GL_INVALID_ENUM、他は名前ごとに、名前の基を足したリストの呼び出しを行う @test(sake::guests gllist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか、描く先を読み書きする途中で止まる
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの渡すどの番地と数でも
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
