//! テクスチャの名前の関数 (glGenTextures・glDeleteTextures・glAreTexturesResident など)。

use sake_gl::memory::{Batch, Batches, Places};
use sake_gl::texture::calls;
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
use super::view::view;

/// テクスチャの名前の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "glAreTexturesResident", narrow pure(view) calls::are_textures_resident),
    api!(Opengl32, "glBindTexture", Do(|(GlEnum(target), GlEnum(name)): (GlEnum, GlEnum)| Command::BindTexture(target, name))),
    api!(Opengl32, "glDeleteTextures", narrow pure(view) calls::delete_textures),
    api!(Opengl32, "glGenTextures", narrow pure(view) calls::gen_textures),
    api!(Opengl32, "glIsTexture", narrow pure(view) calls::is_texture),
    api!(Opengl32, "glPrioritizeTextures", gl_prioritize_textures),
];

/// 一度に出し入れする名前の数。
const BATCH: u32 = 1024;

/// 番地 `at` の並びの `start` 番目からの `count` 個の語。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation の答え
/// - 後: 並びの順の語 @test(sake::guests glfault::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va, Batch) -> Result<Result<Vec<u32>, Reply>, End>)]
pub(super) fn words_at(ctx: &mut Ctx<'_, '_, Opengl32>, at: Va, Batch { start, count }: Batch) -> Result<Result<Vec<u32>, Reply>, End> {
    let process = ctx.process();
    let bytes = read_vec(process, ctx.env(), Va::new(Places::words(at.get()).at(start)), index(Places::words(at.get()).length(count))).or_fault()?;
    Ok(ctx.or_raise(bytes).map(|bytes| bytes.as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)).collect()))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: いつも 0。負の数は GL_INVALID_VALUE、他は [`sake_gl::texture::Textures::prioritize`] @test(sake::guests gltexname::the_default_host_matches_windows)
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
