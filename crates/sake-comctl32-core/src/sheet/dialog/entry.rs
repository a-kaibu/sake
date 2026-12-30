//! PropertySheetA と PropertySheetW の入口。

use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation};

use super::messages::PSH_USECALLBACK;
use super::{Next, Procedure, Request, Sheet, Sheets, Told, copy_of, handles, opening, refused, words};
use crate::cases::Comctl32Case;
use crate::sheet::template;

/// PropertySheetA (`WIDE` は PropertySheetW)。
pub struct PropertySheet<const WIDE: bool>;

impl<const WIDE: bool> Operation for PropertySheet<WIDE> {
    type Args = (Va,);
    type State<'a> = Sheets<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Sheets<'_>, (header,): (Va,)) -> Procedure {
        let [_size, flags, parent, instance, _icon, caption, pages, start, list, callback] = words::<10>(&mut state.guest, header.get())?;
        if flags != PSH_USECALLBACK || parent != 0 || callback == 0 {
            return Err(refused(Comctl32Case::SheetShape));
        }
        if pages == 0 || start != 0 {
            return Err(refused(Comctl32Case::SheetPages));
        }
        // シートの大きさは始めのページから決める。大きさの違うページの混じる形は測っていない。
        let mut copies = Vec::new();
        for handle in handles(&mut state.guest, list, pages)? {
            let wide = state.pages.get(&handle).ok_or_else(|| refused(Comctl32Case::UnknownPage))?.kept.is_none();
            if wide != WIDE {
                return Err(refused(Comctl32Case::MixedPages));
            }
            copies.push(copy_of(state.pages, handle)?);
        }
        let page = copies.first().copied().ok_or_else(|| refused(Comctl32Case::SheetPages))?;
        let size = extent_of(&mut state, page)?;
        for copy in copies {
            if extent_of(&mut state, copy)? != size {
                return Err(refused(Comctl32Case::SheetPages));
            }
        }
        let sheet = Sheet { instance, caption, callback, page, list, pages, wide: WIDE };
        super::allocate(Vec::new(), template::frame(), opening::Stage::Framed { sheet })
    }

    fn resume(state: Sheets<'_>, next: Next, reply: Told) -> Procedure {
        super::proc::resumed(state, next, reply)
    }
}

/// ページの写し `page` のひな形の大きさ (cx と cy の 4 バイト)。
fn extent_of(state: &mut Sheets<'_>, page: u32) -> Result<u32, Halt> {
    let [_, _, _, pointer, ..] = super::page_fields(&mut state.guest, page)?;
    let [size] = words::<1>(&mut state.guest, pointer.wrapping_add(14))?;
    Ok(size)
}
