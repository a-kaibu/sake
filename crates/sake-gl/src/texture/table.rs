//! 色の表の関数 (GL_EXT_paletted_texture)。測ったことは guest/glcoltab.golden と guest/glpalidx.golden。

use sake_geom::Span;
use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::load::MOST;
use super::palette::table_image;
use super::upload::{Elements, Place};
use crate::context::Context;
use crate::error::GlError;
use crate::image::{Image, Packing};
use crate::image::read::{Drafted, Pixels};
use crate::number::{index, word};
use crate::order::{NewTable, OldTable, Order};
use crate::query::Ask;
use crate::query::calls::Written;
use crate::value::Value;
use crate::view::View;

#[cfg(test)]
mod tests;

/// リストに取っておく、形式と型が `kind` で色の数が `count` の画像。読めない引数と多すぎる数は、何も読まない画像。
fn readable(kind: [u32; 2], count: i32) -> Image {
    match table_image(Elements::from(kind), if count > MOST { 0 } else { count }) {
        Ok(image) => image,
        Err(GlError::InvalidEnum | GlError::InvalidValue | GlError::InvalidOperation | GlError::StackOverflow | GlError::StackUnderflow | GlError::OutOfMemory | GlError::InvalidFramebufferOperation) => Image::NONE,
    }
}

/// `glColorTableEXT(target, internalformat, width, format, type, table)`。
///
/// # Errors
///
/// 読めない番地か、扱わない使い方。
pub fn color_table(mut state: View<'_>, (GlEnum(word), GlEnum(internal), GlInt(width), GlEnum(format), GlEnum(kind), from): (GlEnum, GlEnum, GlInt, GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let (new, kind) = (NewTable { word, internal, width }, [format, kind]);
    if matches!(Place::new(word), Ok(Place::Proxy(_))) {
        state.issue_image(Order::ColorTable(new, kind, None))?;
        return Ok(Answer::new(0));
    }
    let image = |_: &Context| Ok(readable(kind, width));
    match state.drafted(from, image)? {
        Drafted::Nothing => {}
        Drafted::Keep(kept) => state.issue_image(Order::ColorTable(new, kind, Some(kept)))?,
        Drafted::Direct(store) => {
            if let Some((context, shared)) = state.current.as_mut() {
                context.load_palette(shared, new, kind, Some(Pixels::Guest(store, from, &mut state.guest)))?;
            }
        }
    }
    Ok(Answer::new(0))
}

/// `glColorSubTableEXT(target, start, count, format, type, data)`。
///
/// # Errors
///
/// 読めない番地か、扱わない使い方。
pub fn color_sub_table(mut state: View<'_>, (GlEnum(word), GlInt(start), GlInt(count), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let (old, kind) = (OldTable { word, start, count }, [format, kind]);
    let image = |_: &Context| Ok(readable(kind, count));
    match state.drafted(from, image)? {
        Drafted::Nothing => {}
        Drafted::Keep(kept) => state.issue_image(Order::ColorSubTable(old, kind, kept))?,
        Drafted::Direct(store) => {
            if let Some((context, shared)) = state.current.as_mut() {
                context.replace_palette(shared, old, kind, Pixels::Guest(store, from, &mut state.guest))?;
            }
        }
    }
    Ok(Answer::new(0))
}

/// `glGetColorTableEXT(target, format, type, data)`。表の色を glPixelStore の並びで書く。
///
/// # Errors
///
/// 書けない番地がある。
pub fn get_color_table(mut state: View<'_>, (GlEnum(target), GlEnum(format), GlEnum(kind), out): (GlEnum, GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let made = state.ask(|context, shared| {
        context.settle_transfer();
        let (colors, image) = context.shown_table(shared, target, Elements::from([format, kind]))?;
        let Packing::Elements(element) = image.packing else { return Ok(None) };
        let (store, reading) = (context.pack, context.reading());
        let piece = image.piece(&store, 0, Span { start: 0, len: image.width });
        let mut bytes = vec![0; index(word(piece.len))];
        colors.read(&reading, &image.format, element, store.swap, 0, &mut bytes);
        Ok(Some((piece, bytes, image.unit(false))))
    });
    if let Some((piece, bytes, unit)) = made.absent(Absent::Unset, None) {
        state.put_whole(piece.address(out), &bytes, unit)?;
    }
    Ok(Answer::new(0))
}

/// `glGetColorTableParameter{f,i}vEXT(target, pname, params)`。誤りと、文脈の無いときは何も書かない。
///
/// # Errors
///
/// 書けない番地がある。
pub fn get_color_table_parameter<T: Written>(mut state: View<'_>, (GlEnum(target), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let values = state.ask(|context, shared| context.table_value(shared, Ask { of: target, name }).map(|value| vec![Value::Int(value)]));
    state.store::<T>(at, values)
}
