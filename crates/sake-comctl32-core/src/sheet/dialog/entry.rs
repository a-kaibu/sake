//! PropertySheetA と PropertySheetW の入口。

use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation};

use super::messages::PSH_USECALLBACK;
use super::{Next, Procedure, Request, Sheet, Sheets, Told, copy_of, handles, opening, refused, words};
use crate::cases::Comctl32Case;
use crate::sheet::{layout, template};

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
        if start >= pages {
            return Err(refused(Comctl32Case::SheetPages));
        }
        let mut copies = Vec::new();
        for handle in handles(&mut state.guest, list, pages)? {
            let wide = state.pages.get(&handle).ok_or_else(|| refused(Comctl32Case::UnknownPage))?.kept.is_none();
            if wide != WIDE {
                return Err(refused(Comctl32Case::MixedPages));
            }
            copies.push(copy_of(state.pages, handle)?);
        }
        let page = copies.get(sake_num::host_len(start)).copied().ok_or_else(|| refused(Comctl32Case::SheetPages))?;
        // シートの大きさは全てのページの大きい方の幅と高さで決まる (guest/sheetpages.golden の wider second)。
        let size = extent_of(&mut state, page)?;
        let mut largest = size;
        for copy in copies {
            largest = layout::Units(largest).covering(layout::Units(extent_of(&mut state, copy)?)).0;
        }
        let larger = if largest == size { 0 } else { largest };
        let sheet = Sheet { instance, caption, callback, page, list, pages, start, larger, wide: WIDE };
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
