//! テクスチャの名前の関数。誤りは文脈に残し、結果は 0。今の文脈が無ければ何もしない。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use crate::error::GlError;
use crate::memory::{Batch, Batches, Places, name_bytes};
use crate::view::View;

#[cfg(test)]
mod tests;

/// 一度に出し入れする名前の数。
const BATCH: u32 = 1024;

impl View<'_> {
    /// glBegin と glEnd の外で渡された名前の数。負の数は GL_INVALID_VALUE。
    fn counted(&mut self, count: i32) -> Option<u32> {
        self.act(|_, _| u32::try_from(count).map_err(|_| GlError::InvalidValue))
    }
}

/// `glPrioritizeTextures(n, textures, priorities)`。負の数は GL_INVALID_VALUE。
///
/// # Errors
///
/// 読めない番地がある。
pub fn prioritize_textures(mut state: View<'_>, (GlInt(count), names, priorities): (GlInt, Va, Va)) -> Result<Answer, Halt> {
    let Some(count) = state.taken(|_| u32::try_from(count).map_err(|_| GlError::InvalidValue)) else { return Ok(Answer::new(0)) };
    for batch in (Batches { count, size: BATCH }).split() {
        let named = state.words(names, batch)?;
        let kept = state.words(priorities, batch)?.into_iter().map(f32::from_bits).collect();
        state.prioritize(named, kept);
    }
    Ok(Answer::new(0))
}

/// `glGenTextures(n, textures)`。
///
/// # 契約
/// - 後: 負の数は GL_INVALID_VALUE、NULL の番地には何もせず、他は続いた空きの名前を書いて、渡したことにする @test(sake-gl texture::calls::tests::names_are_handed_out_and_deleted)
pub fn gen_textures(mut state: View<'_>, (GlInt(count), out): (GlInt, Va)) -> Result<Answer, Halt> {
    let Some(count) = state.counted(count).filter(|_| out != Va::new(0)) else { return Ok(Answer::new(0)) };
    let Some(first) = state.ask(|_, shared| Ok(shared.textures.free(count))) else { return Ok(Answer::new(0)) };
    for batch in (Batches { count, size: BATCH }).split() {
        state.put_whole(Va::new(Places::words(out.get()).at(batch.start)), &name_bytes(first, &batch), 4)?;
    }
    state.ask(|_, shared| {
        shared.textures.hand_out(Batch { start: 0, count }.range(first));
        Ok(())
    });
    Ok(Answer::new(0))
}

/// `glDeleteTextures(n, textures)`。
///
/// # 契約
/// - 後: 負の数は GL_INVALID_VALUE、他は [`crate::texture::Textures::delete`] @test(sake-gl texture::calls::tests::names_are_handed_out_and_deleted)
pub fn delete_textures(mut state: View<'_>, (GlInt(count), from): (GlInt, Va)) -> Result<Answer, Halt> {
    let Some(count) = state.counted(count) else { return Ok(Answer::new(0)) };
    for batch in (Batches { count, size: BATCH }).split() {
        let names = state.words(from, batch)?;
        state.ask(|context, shared| {
            context.framebuffers.forget_textures(&names);
            context.textures.delete(shared, &names);
            Ok(())
        });
    }
    Ok(Answer::new(0))
}

/// `glIsTexture(texture)`。
///
/// # 契約
/// - 後: テクスチャを持つ名前なら 1。渡しただけの名前と、glBegin と glEnd の間と、文脈の無いときは 0 @test(sake-gl texture::calls::tests::names_are_handed_out_and_deleted)
pub fn is_texture(mut state: View<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    let known = state.act(|_, shared| Ok(shared.textures.find(name).is_some()));
    Ok(Answer::new(u32::from(known.absent(Absent::Unset, false))))
}

/// `glAreTexturesResident(n, textures, residences)`。
///
/// # 契約
/// - 後: 全ての名前のテクスチャを描いたことがあれば 1、無ければ 0 で、どちらも名前ごとの印を書く。テクスチャの無い名前は GL_INVALID_VALUE で、その前までの印を書いて 0。名前は一つずつ読み、知らない名前の後は読まない。0 個は 0 @test(sake-gl texture::calls::tests::names_are_handed_out_and_deleted)
pub fn are_textures_resident(mut state: View<'_>, (GlInt(count), from, out): (GlInt, Va, Va)) -> Result<Answer, Halt> {
    let Some(count) = state.counted(count) else { return Ok(Answer::new(0)) };
    let mut all = count != 0;
    for start in 0..count {
        let name = state.words(from, Batch { start, count: 1 })?.first().copied().absent(Absent::Empty, 0);
        let found = state.ask(|_, shared| shared.textures.find(name).and_then(|key| shared.textures.get(key)).map(|object| object.resident).ok_or(GlError::InvalidValue));
        let Some(resident) = found else { return Ok(Answer::new(0)) };
        state.guest.write(Va::new(Places::bytes(out.get()).at(start)), &[u8::from(resident)])?;
        all = all && resident;
    }
    Ok(Answer::new(u32::from(all)))
}
