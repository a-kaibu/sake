//! テクスチャの画像の番地を渡す関数と、読む関数 (glTexImage・glTexSubImage・glGetTexImage)。

use sake_geom::Span;
use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Coord, Extent, GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::Target;
use super::level::Reading;
use super::upload::{Elements, Place, Rect, Shown, Size, Spot, Whole};
use crate::cases::GlCase;
use crate::context::Context;
use crate::error::GlError;
use crate::image::{Image, Packing};
use crate::image::read::{Drafted, Pixels};
use crate::number::{index, word};
use crate::order::{NewLevel, OldLevel, Order};
use crate::view::View;

#[cfg(test)]
mod tests;

/// 画像を持たずに取っておくか今行う、新しい画像の呼び出し。
fn given_whole(mut state: View<'_>, new: NewLevel, kind: [u32; 2], from: Va) -> Result<Answer, Halt> {
    let done = Ok(Answer::new(0));
    if from.get() == 0 || matches!(Place::new(new.word), Ok(Place::Proxy(_))) {
        state.issue_image(Order::LoadTexture(new, kind, None))?;
        return done;
    }
    // 大きさの決まらない引数はここで誤りになり、他の誤りは、画像を持たずに取っておいて行うときに確かめる。
    let image = |context: &Context| {
        Whole::sizing(&new, kind.into())?;
        match Whole::given(new.target, Spot { word: new.word, level: new.level }, new.internal, new.size, kind.into(), context.groups.sides()) {
            Ok((_, image)) => Ok(image),
            Err(GlError::InvalidEnum | GlError::InvalidValue | GlError::InvalidOperation | GlError::StackOverflow | GlError::StackUnderflow | GlError::OutOfMemory | GlError::InvalidFramebufferOperation) => Ok(Image::NONE),
        }
    };
    match state.drafted(from, image)? {
        Drafted::Nothing => {}
        Drafted::Keep(kept) => state.issue_image(Order::LoadTexture(new, kind, Some(kept)))?,
        Drafted::Direct(store) => {
            if let Some((context, shared)) = state.current.as_mut() {
                context.load_image(shared, new, kind, Some(Pixels::Guest(store, from, &mut state.guest)))?;
            }
        }
    }
    done
}

/// 画像の一部を替える呼び出しを、取っておくか今行う。
fn given_part(mut state: View<'_>, old: OldLevel, kind: [u32; 2], from: Va) -> Result<Answer, Halt> {
    match state.drafted(from, |_| old.rect.image(kind.into()))? {
        Drafted::Nothing => {}
        Drafted::Keep(kept) => state.issue_image(Order::PutTexture(old, kind, kept))?,
        Drafted::Direct(store) => {
            if let Some((context, shared)) = state.current.as_mut() {
                context.replace_image(shared, old, kind, Pixels::Guest(store, from, &mut state.guest))?;
            }
        }
    }
    Ok(Answer::new(0))
}

/// `glTexImage1D(target, level, internalformat, width, border, format, type, pixels)`。
///
/// # Errors
///
/// 読めない番地か、扱わない使い方。
pub fn tex_image_1d(state: View<'_>, (GlEnum(word), GlInt(level), GlEnum(internal), Extent(width), GlInt(border), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlEnum, Extent, GlInt, GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    given_whole(state, NewLevel { target: Target::Line, word, level, internal, size: Size { width, height: 1, border } }, [format, kind], from)
}

/// `glTexImage2D`。
///
/// # Errors
///
/// 読めない番地か、扱わない使い方。
pub fn tex_image_2d(state: View<'_>, (GlEnum(word), GlInt(level), GlEnum(internal), Extent(width), Extent(height), GlInt(border), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlEnum, Extent, Extent, GlInt, GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    given_whole(state, NewLevel { target: Target::Plane, word, level, internal, size: Size { width, height, border } }, [format, kind], from)
}

/// `glTexSubImage1D`。
///
/// # Errors
///
/// 読めない番地か、扱わない使い方。
pub fn tex_sub_image_1d(state: View<'_>, (GlEnum(word), GlInt(level), Coord(x), Extent(width), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, Coord, Extent, GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    given_part(state, OldLevel { target: Target::Line, word, level, rect: Rect { x, y: 0, width, height: 1 } }, [format, kind], from)
}

/// `glTexSubImage2D`。
///
/// # Errors
///
/// 読めない番地か、扱わない使い方。
pub fn tex_sub_image_2d(state: View<'_>, (GlEnum(word), GlInt(level), Coord(x), Coord(y), Extent(width), Extent(height), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, Coord, Coord, Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    given_part(state, OldLevel { target: Target::Plane, word, level, rect: Rect { x, y, width, height } }, [format, kind], from)
}

/// `glGetTexImage(target, level, format, type, pixels)`。
///
/// # Errors
///
/// 書けない番地か、色の表の外の番号。
pub fn get_tex_image(mut state: View<'_>, (GlEnum(target), GlInt(level), GlEnum(format), GlEnum(kind), out): (GlEnum, GlInt, GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let made = state.ask(|context, shared| {
        let (level, palette, image) = match context.shown_texture(shared, Spot { word: target, level }, Elements { format, kind })? {
            Shown::Empty => return Ok(Some(Vec::new())),
            Shown::Past => return Ok(None),
            Shown::Read(level, palette, image) => (level, palette, image),
        };
        let Packing::Elements(element) = image.packing else { return Ok(Some(Vec::new())) };
        let (store, reading) = (context.pack, Reading { palette, ..context.reading() });
        let mut rows = Vec::new();
        for row in 0..if image.width == 0 { 0 } else { image.height } {
            let piece = image.piece(&store, row, Span { start: 0, len: image.width });
            let mut bytes = vec![0; index(word(piece.len))];
            level.read(&reading, &image.format, element, store.swap, row, &mut bytes);
            rows.push((piece, bytes, image.unit(false)));
        }
        Ok(Some(rows))
    });
    let Some(made) = made.absent_with(Absent::Unset, || Some(Vec::new())) else { return Err(Halt::Refused(GlCase::IndexPastTable.into())) };
    for (piece, bytes, unit) in made {
        state.put_whole(piece.address(out), &bytes, unit)?;
    }
    Ok(Answer::new(0))
}
