//! `DestroyPropertySheetPage` と、閉じるシートが持つページの片付け。

use sake_save::Save;
use sake_winapi::alloc::Release;
use sake_winapi::invoke::Invoke;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{PAGE_HEAD, PSPCB_RELEASE, Pages, Request, Told, add, mismatched, notify};
use crate::cases::Comctl32Case;

/// Win32 の TRUE。
const TRUE: u32 = 1;

/// 壊す途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Destroying {
    /// `PSPCB_RELEASE` を呼んだ。値はページ。
    Releasing(u32),
    /// ブロックを放している。値は残り。
    Freeing(Vec<u32>),
}

/// ページを壊す。呼び返しがあれば `PSPCB_RELEASE` を呼んでから、親の数を 1 引き、写しと文字列を返して TRUE。最後のエラーは変えない。
pub struct DestroyPage;

impl Operation for DestroyPage {
    type Args = (sake_winapi::args::PropertyPage,);
    type State<'a> = Pages<'a>;
    type Ask = Request;
    type Next = Destroying;

    fn start(mut state: Pages<'_>, (page,): Self::Args) -> Result<Step<Request, Destroying>, Halt> {
        let page = page.0;
        match state.duties(page)?.call() {
            Some(target) => Ok(Step::Ask(Request::Call(notify(target, PSPCB_RELEASE, page)), Destroying::Releasing(page))),
            None => Ok(freeing(forget(state, page)?)),
        }
    }

    fn resume(state: Pages<'_>, next: Destroying, reply: Told) -> Result<Step<Request, Destroying>, Halt> {
        match (next, reply) {
            (Destroying::Releasing(page), Told::Returned(_)) => Ok(freeing(forget(state, page)?)),
            (Destroying::Freeing(rest), Told::Released(true)) => Ok(freeing(rest)),
            (Destroying::Releasing(_) | Destroying::Freeing(_), _) => Err(mismatched()),
        }
    }
}

/// 残りのブロックを一つずつ放し、無くなれば TRUE。
fn freeing(mut rest: Vec<u32>) -> Step<Request, Destroying> {
    match rest.pop() {
        Some(block) => Step::Ask(Request::Release(Release { block }), Destroying::Freeing(rest)),
        None => Step::Done(Answer::new(TRUE)),
    }
}

/// `PSPCB_RELEASE` の呼び返しが戻った後の、ページ `page` の片付け。親の数を 1 引いて覚えを捨て、放すブロックを返す (放す順の逆)。
///
/// # Errors
///
/// 呼び返しが壊したページは扱わない使い方、書けない親の数は例外。
pub fn forget(mut state: Pages<'_>, page: u32) -> Result<Vec<u32>, Halt> {
    let duties = state.duties(page)?;
    if let Some(count) = duties.counted() {
        add(&mut state.guest, count, u32::MAX)?;
    }
    let mut blocks = Vec::new();
    if let Some(known) = state.pages.remove(&page) {
        blocks.push(page);
        blocks.extend(known.texts.into_iter().rev());
    }
    Ok(blocks)
}

/// 閉じるシートの持つ、写しが `copy` のページを壊す前の `PSPCB_RELEASE` の呼び出し。
///
/// # Errors
///
/// 作ったページでない写し、呼び返しの無いページ (シートで測っていない) は扱わない使い方。
pub fn release_call(mut state: Pages<'_>, copy: u32) -> Result<Invoke, Halt> {
    let page = copy.wrapping_sub(PAGE_HEAD);
    let target = state.duties(page)?.call().ok_or(Halt::Refused(Comctl32Case::SheetPageShape.into()))?;
    Ok(notify(target, PSPCB_RELEASE, page))
}
