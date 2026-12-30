//! 面と立体の方法を呼ぶ形と、戻った中身の読み方。

use sake_winapi::invoke::Argument;
use sake_winapi::step::Halt;

use super::types::{Job, Step, Surface};
use super::{DESC_BYTES, GET_DESC, GET_SURFACE_LEVEL, LOCK_BOX, LOCK_RECT, Next, Texturing, UNLOCK_BOX, UNLOCK_RECT, VOLUME_DESC, VOLUME_DESC_BYTES};
use crate::calls::texture::Shape;
use crate::calls::{Math, broken, call, refused};
use crate::cases::D3dx9Case;
use crate::load::{Filter, Format, Refused};

/// `object` の方法を呼んで待つ。
pub(super) fn invoke(state: &mut Math<'_>, object: u32, slot: u32, rest: Vec<Argument>, job: Job) -> Next {
    call(state, (object, slot), rest, Texturing::Paint(job))
}

/// 引数の無い方法を呼び、`step` で待つ。
pub(super) fn plain(state: &mut Math<'_>, object: u32, slot: u32, step: Step, job: Job) -> Next {
    invoke(state, object, slot, Vec::new(), Job { step, ..job })
}

/// テクスチャの `level` 段目 (立方体は書いている面の) の面か立体を取る。
pub(super) fn surface_level(state: &mut Math<'_>, job: Job, texture: u32, level: u32, step: Step) -> Next {
    let face = (job.ask.shape == Shape::Cube).then_some(Argument::Value(job.face));
    let args = face.into_iter().chain([Argument::Value(level), Argument::Block(vec![0; 4])]).collect();
    invoke(state, texture, GET_SURFACE_LEVEL, args, Job { step, ..job })
}

/// 面か立体の形を聞く。
pub(super) fn describe(state: &mut Math<'_>, job: Job, surface: u32, step: Step) -> Next {
    let (slot, size) = if job.ask.shape == Shape::Volume { (VOLUME_DESC, VOLUME_DESC_BYTES) } else { (GET_DESC, DESC_BYTES) };
    invoke(state, surface, slot, vec![Argument::Block(vec![0; size])], Job { step, ..job })
}

/// 面か立体をロックする。
pub(super) fn lock(state: &mut Math<'_>, job: Job, surface: u32, flags: u32, step: Step) -> Next {
    let (slot, size) = if job.ask.shape == Shape::Volume { (LOCK_BOX, 12) } else { (LOCK_RECT, 8) };
    invoke(state, surface, slot, vec![Argument::Block(vec![0; size]), Argument::Value(0), Argument::Value(flags)], Job { step, ..job })
}

/// 面か立体のロックを解く。
pub(super) fn unlock(state: &mut Math<'_>, job: Job, surface: u32, step: Step) -> Next {
    let slot = if job.ask.shape == Shape::Volume { UNLOCK_BOX } else { UNLOCK_RECT };
    plain(state, surface, slot, step, job)
}

/// 戻った中身の `block` 番目の `at` 語目。
pub(super) fn word(contents: &[Vec<u8>], block: usize, at: usize) -> Result<u32, Halt> {
    contents.get(block).and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(broken("装置に渡した中身が戻っていない"))
}

/// GetDesc の中身を面に入れる。
pub(super) fn described(shape: Shape, surface: Surface, contents: &[Vec<u8>]) -> Result<Surface, Halt> {
    let (width, height, depth) = if shape == Shape::Volume { (word(contents, 0, 4)?, word(contents, 0, 5)?, word(contents, 0, 6)?) } else { (word(contents, 0, 6)?, word(contents, 0, 7)?, 1) };
    Ok(Surface { format: word(contents, 0, 0)?, width, height, depth, ..surface })
}

/// LockRect か LockBox の中身を面に入れる。ロックできない面は止める。
pub(super) fn locked(shape: Shape, surface: Surface, succeeded: bool, contents: &[Vec<u8>]) -> Result<Surface, Halt> {
    if !succeeded {
        return Err(refused(D3dx9Case::UnlockableSurface));
    }
    let (slice, bits) = if shape == Shape::Volume { (word(contents, 0, 1)?, word(contents, 0, 2)?) } else { (0, word(contents, 0, 1)?) };
    Ok(Surface { pitch: word(contents, 0, 0)?, slice, bits, ..surface })
}

/// 形式の番号の画素の形。
pub(super) fn format_of(code: u32) -> Result<Format, Halt> {
    Format::from_code(code).ok_or(refused(D3dx9Case::UnmeasuredSurfaceFormat))
}

/// フィルタの旗を読む。拒む値は `None`。
pub(super) fn filter_of(flags: u32) -> Result<Option<Filter>, Halt> {
    match Filter::read(flags) {
        Ok(filter) => Ok(Some(filter)),
        Err(Refused::Invalid) => Ok(None),
        Err(Refused::Unmeasured) => Err(refused(D3dx9Case::UnmeasuredFilter)),
    }
}
