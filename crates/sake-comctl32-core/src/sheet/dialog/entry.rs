//! PropertySheetA と PropertySheetW の入口。

use std::marker::PhantomData;
use sake_winapi::encoding::Letters;
use sake_winapi::guest::Va;
use sake_winapi::step::Operation;

use super::messages::{PSH_USEHICON, PSH_USEICONID, PSH_USEPSTARTPAGE, PSH_MODELESS, PSH_HASHELP, PSH_NOAPPLYNOW, PSH_NOCONTEXTHELP, PSH_PROPSHEETPAGE, PSH_PROPTITLE, PSH_USECALLBACK, PSH_WIZARD};
use super::{Next, Procedure, Request, Sheets, Told, gathering, refused, words};
use crate::cases::Comctl32Case;

/// PropertySheetA (`L` は PropertySheetW)。
pub struct PropertySheet<L>(PhantomData<L>);

impl<L: Letters> Operation for PropertySheet<L> {
    type Args = (Va,);
    type State<'a> = Sheets<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Sheets<'_>, (header,): (Va,)) -> Procedure {
        let [_size, flags, parent, instance, icon, caption, pages, start, list, callback] = words::<10>(&mut state.guest, header.get())?;
        if flags & !(PSH_PROPSHEETPAGE | PSH_NOAPPLYNOW | PSH_USECALLBACK | PSH_PROPTITLE | PSH_HASHELP | PSH_NOCONTEXTHELP | PSH_WIZARD | PSH_USEHICON | PSH_USEICONID | PSH_USEPSTARTPAGE | PSH_MODELESS) != 0 {
            return Err(refused(Comctl32Case::SheetShape));
        }
        // 題名の形は文字列の題名から作る (資源の番号の題名は扱わない)。
        if flags & PSH_PROPTITLE != 0 && caption <= 0xFFFF {
            return Err(refused(Comctl32Case::SheetShape));
        }
        // ウィザードの題名は今のページの題名で、PSH_PROPTITLE と合わせた形は測っていない。
        if flags & PSH_PROPTITLE != 0 && flags & PSH_WIZARD != 0 {
            return Err(refused(Comctl32Case::SheetShape));
        }
        // 両方の旗と、ウィザードのアイコンは測っていない。
        let icons = flags & (PSH_USEHICON | PSH_USEICONID);
        if icons == (PSH_USEHICON | PSH_USEICONID) || icons != 0 && flags & PSH_WIZARD != 0 {
            return Err(refused(Comctl32Case::SheetShape));
        }
        // モードレスのウィザードは測っていない。
        if flags & PSH_MODELESS != 0 && flags & PSH_WIZARD != 0 {
            return Err(refused(Comctl32Case::SheetShape));
        }
        let icon = if icons == 0 { 0 } else { icon };
        if flags & PSH_USEPSTARTPAGE == 0 && start >= pages {
            return Err(refused(Comctl32Case::SheetPages));
        }
        let callback = if flags & PSH_USECALLBACK == 0 { 0 } else { callback };
        let given = gathering::Given { instance, caption, callback, list, pages, start, apply: flags & PSH_NOAPPLYNOW == 0, encoding: L::ENCODING, parent, options: flags, icon };
        if flags & PSH_PROPSHEETPAGE == 0 { gathering::framed(&mut state, given, 0) } else { gathering::gather(given) }
    }

    fn resume(state: Sheets<'_>, next: Next, reply: Told) -> Procedure {
        super::proc::resumed(state, next, reply)
    }
}
