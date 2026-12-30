//! 表示リストの名前と、作り始めと作り終わりの関数。誤りは文脈に残し、結果は 0。今の文脈が無ければ何もしない。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::{Asked, Names};
use crate::cases::GlCase;
use crate::context::Context;
use crate::error::GlError;
use crate::view::View;

#[cfg(test)]
mod tests;

/// `glNewList(list, mode)`。
///
/// # 契約
/// - 後: [`Context::new_list`] @test(sake-gl list::calls::tests::lists_are_made_and_deleted)
pub fn new_list(mut state: View<'_>, (GlEnum(name), GlEnum(making)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    state.ask(|context, _| context.new_list(Asked { name, making }));
    Ok(Answer::new(0))
}

/// `glEndList()`。
///
/// # 契約
/// - 後: [`Context::end_list`] @test(sake-gl list::calls::tests::lists_are_made_and_deleted)
pub fn end_list(mut state: View<'_>, (): ()) -> Result<Answer, Halt> {
    state.ask(Context::end_list);
    Ok(Answer::new(0))
}

/// `glGenLists(range)`。
///
/// # 契約
/// - 後: 続いた空のリストの初めの名前。負の数は GL_INVALID_VALUE で 0、0 個と、続いた空きの無い数は 0 @test(sake-gl list::calls::tests::lists_are_made_and_deleted)
pub fn gen_lists(mut state: View<'_>, (GlInt(count),): (GlInt,)) -> Result<Answer, Halt> {
    let first = state.act(|_, shared| {
        let count = u32::try_from(count).map_err(|_| GlError::InvalidValue)?;
        Ok(shared.lists.reserve(count))
    });
    Ok(Answer::new(first.flatten().absent(Absent::Declined, 0)))
}

/// `glIsList(list)`。
///
/// # 契約
/// - 後: リストのある名前なら 1、無ければ 0 @test(sake-gl list::calls::tests::lists_are_made_and_deleted)
pub fn is_list(mut state: View<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    let held = state.act(|_, shared| Ok(shared.lists.orders(name).is_some()));
    Ok(Answer::new(u32::from(held.absent(Absent::Declined, false))))
}

/// `glDeleteLists(list, range)`。
///
/// # 契約
/// - 拒む: 名前 0xffffffff のリストを消す使い方は、Windows が落ちるので扱わない
/// - 後: 負の数は GL_INVALID_VALUE、他は 32 ビットで回る続きの名前のリストを消す @test(sake-gl list::calls::tests::lists_are_made_and_deleted)
pub fn delete_lists(mut state: View<'_>, (GlEnum(first), GlInt(count)): (GlEnum, GlInt)) -> Result<Answer, Halt> {
    let deleted = state.act(|_, shared| {
        let count = u32::try_from(count).map_err(|_| GlError::InvalidValue)?;
        let crashes = shared.lists.reaches_the_last(Names { first, count });
        if !crashes {
            shared.lists.delete(Names { first, count });
        }
        Ok(!crashes)
    });
    if deleted == Some(false) { Err(Halt::Refused(GlCase::LastList.into())) } else { Ok(Answer::new(0)) }
}
