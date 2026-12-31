//! PropertySheetA と PropertySheetW の入口。

use sake_winapi::guest::Va;
use sake_winapi::step::Operation;

use super::messages::{PSH_NOAPPLYNOW, PSH_PROPSHEETPAGE, PSH_USECALLBACK};
use super::{Next, Procedure, Request, Sheets, Told, gathering, refused, words};
use crate::cases::Comctl32Case;

/// PropertySheetA (`WIDE` は PropertySheetW)。
pub struct PropertySheet<const WIDE: bool>;

impl<const WIDE: bool> Operation for PropertySheet<WIDE> {
    type Args = (Va,);
    type State<'a> = Sheets<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Sheets<'_>, (header,): (Va,)) -> Procedure {
        let [_size, flags, parent, instance, _icon, caption, pages, start, list, callback] = words::<10>(&mut state.guest, header.get())?;
        if flags & !(PSH_PROPSHEETPAGE | PSH_NOAPPLYNOW | PSH_USECALLBACK) != 0 || parent != 0 {
            return Err(refused(Comctl32Case::SheetShape));
        }
        if start >= pages {
            return Err(refused(Comctl32Case::SheetPages));
        }
        let callback = if flags & PSH_USECALLBACK == 0 { 0 } else { callback };
        let given = gathering::Given { instance, caption, callback, list, pages, start, apply: flags & PSH_NOAPPLYNOW == 0, wide: WIDE };
        if flags & PSH_PROPSHEETPAGE == 0 { gathering::framed(&mut state, given, 0) } else { gathering::gather(given) }
    }

    fn resume(state: Sheets<'_>, next: Next, reply: Told) -> Procedure {
        super::proc::resumed(state, next, reply)
    }
}
