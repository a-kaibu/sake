//! テクスチャの名前の関数 (glGenTextures・glDeleteTextures・glAreTexturesResident など)。

use sake_gl::memory::{Batch, Batches, Places, name_bytes};
use sake_num::{Absent, OrAbsent};
use sake_gl::command::Command;
use sake_gl::error::GlError;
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
use super::commands::Do;
use super::orders::{submit, taken};
use super::images::write_part;
use super::paint::checked;
use super::query::ask_both;

/// テクスチャの名前の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "glAreTexturesResident", gl_are_textures_resident),
    api!(Opengl32, "glBindTexture", Do(|(GlEnum(target), GlEnum(name)): (GlEnum, GlEnum)| Command::BindTexture(target, name))),
    api!(Opengl32, "glDeleteTextures", gl_delete_textures),
    api!(Opengl32, "glGenTextures", gl_gen_textures),
    api!(Opengl32, "glIsTexture", gl_is_texture),
    api!(Opengl32, "glPrioritizeTextures", gl_prioritize_textures),
];

/// 一度に出し入れする名前の数。
const BATCH: u32 = 1024;

/// 名前の数 `count`。
///
/// # 契約
/// - 拒む: 今の文脈が無ければ `None`。glBegin と glEnd の間は GL_INVALID_OPERATION を、負の数は GL_INVALID_VALUE を記録して `None`
/// - 後: 同じ数 @test(sake::guests gltexname::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, i32) -> Option<u32>)]
fn counted(ctx: &mut Ctx<'_, '_, Opengl32>, count: i32) -> Option<u32> {
    checked(ctx, |_| u32::try_from(count).map_err(|_| GlError::InvalidValue))
}

/// 番地 `at` の並びの `start` 番目からの `count` 個の語。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation の答え
/// - 後: 並びの順の語 @test(sake::guests glfault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va, Batch) -> Result<Result<Vec<u32>, Reply>, End>)]
fn words_at(ctx: &mut Ctx<'_, '_, Opengl32>, at: Va, Batch { start, count }: Batch) -> Result<Result<Vec<u32>, Reply>, End> {
    let process = ctx.process();
    let bytes = read_vec(process, ctx.env(), Va::new(Places::words(at.get()).at(start)), index(Places::words(at.get()).length(count))).or_fault()?;
    Ok(ctx.or_raise(bytes).map(|bytes| bytes.as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)).collect()))
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: いつも 0。負の数は GL_INVALID_VALUE、NULL の番地には何もせず、他は続いた空きの名前を書いて、渡したことにする @test(sake::guests gltexname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlInt, Va)) -> Result<Reply, End>)]
fn gl_gen_textures(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(count), out): (GlInt, Va)) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let Some(count) = counted(ctx, count).filter(|_| out.get() != 0) else { return done };
    let Some(first) = ask_both(ctx, |_, shared| Ok(shared.textures.free(count))) else { return done };
    for batch in (Batches { count, size: BATCH }).split() {
        if let Some(reply) = write_part(ctx, Va::new(Places::words(out.get()).at(batch.start)), &name_bytes(first, &batch), 4)? {
            return Ok(reply);
        }
    }
    ask_both(ctx, |_, shared| {
        shared.textures.hand_out(Batch { start: 0, count }.range(first));
        Ok(())
    });
    done
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: いつも 0。負の数は GL_INVALID_VALUE、他は [`sake_gl::texture::Textures::delete`] @test(sake::guests gltexname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlInt, Va)) -> Result<Reply, End>)]
fn gl_delete_textures(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(count), names): (GlInt, Va)) -> Result<Reply, End> {
    let Some(count) = counted(ctx, count) else { return Ok(Reply::Return(0)) };
    for batch in (Batches { count, size: BATCH }).split() {
        let names = match words_at(ctx, names, batch)? {
            Ok(names) => names,
            Err(reply) => return Ok(reply),
        };
        ask_both(ctx, |context, shared| {
            context.textures.delete(shared, &names);
            Ok(())
        });
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: なし
/// - 後: テクスチャを持つ名前なら 1。渡しただけの名前と、glBegin と glEnd の間と、文脈の無いときは 0 @test(sake::guests gltexname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 起きない (答えは値だけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn gl_is_texture(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name),): (GlEnum,)) -> Result<Reply, End> {
    let is_known = ask_both(ctx, |context, shared| {
        context.outside()?;
        Ok(shared.textures.find(name).is_some())
    });
    Ok(Reply::Return(u32::from(is_known.absent(Absent::Unset, false))))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: いつも 0。負の数は GL_INVALID_VALUE、他は [`sake_gl::texture::Textures::prioritize`] @test(sake::guests gltexname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlInt, Va, Va)) -> Result<Reply, End>)]
fn gl_prioritize_textures(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(count), names, priorities): (GlInt, Va, Va)) -> Result<Reply, End> {
    let Some(count) = taken(ctx, |_| u32::try_from(count).map_err(|_| GlError::InvalidValue))? else { return Ok(Reply::Return(0)) };
    for batch in (Batches { count, size: BATCH }).split() {
        let names = match words_at(ctx, names, batch)? {
            Ok(names) => names,
            Err(reply) => return Ok(reply),
        };
        let priorities: Vec<_> = match words_at(ctx, priorities, batch)? {
            Ok(words) => words.into_iter().map(f32::from_bits).collect(),
            Err(reply) => return Ok(reply),
        };
        submit(ctx, Order::Prioritize(names, priorities))?;
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: 全ての名前のテクスチャを描いたことがあれば 1、無ければ 0 で、どちらも名前ごとの印を書く。テクスチャの無い名前は GL_INVALID_VALUE で、その前までの印を書いて 0。名前は一つずつ読み、知らない名前の後は読まない。0 個は 0 @test(sake::guests gltexname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlInt, Va, Va)) -> Result<Reply, End>)]
fn gl_are_textures_resident(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(count), names, out): (GlInt, Va, Va)) -> Result<Reply, End> {
    let Some(count) = counted(ctx, count) else { return Ok(Reply::Return(0)) };
    let mut all = count != 0;
    for start in 0..count {
        let name = match words_at(ctx, names, Batch { start, count: 1 })? {
            Ok(names) => names.first().copied().absent(Absent::Empty, 0),
            Err(reply) => return Ok(reply),
        };
        let found = ask_both(ctx, |_, shared| shared.textures.find(name).and_then(|key| shared.textures.get(key)).map(|object| object.resident).ok_or(GlError::InvalidValue));
        let Some(resident) = found else { return Ok(Reply::Return(0)) };
        if let Some(reply) = write_part(ctx, Va::new(Places::bytes(out.get()).at(start)), &[u8::from(resident)], 1)? {
            return Ok(reply);
        }
        all = all && resident;
    }
    Ok(Reply::Return(u32::from(all)))
}
