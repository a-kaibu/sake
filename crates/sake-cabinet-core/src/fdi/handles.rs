//! `FDICreate`・`FDIIsCabinet`・`FDIDestroy`。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::Number;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::portable::{CodeAt, SizeT};
use sake_winapi::step::{Answer, Operation, Step};
use sake_winapi::word::Word;
use sake_winapi::word::{FALSE, TRUE};

use super::{Fdi, Unpacked, Unpacker};
use crate::header::{HEADER, Probe, probe};

/// FDICreate が pfnalloc に頼む大きさ。HFDI の中の番地の欄が x64 で大きい (guest/x64fdiopen.golden)。
const fn handle_bytes(word: Word) -> u32 {
    match word {
        Word::Narrow => 0x804,
        Word::Wide => 0x890,
    }
}

/// FDIIsCabinet が読む大きさ。
const HEADER_BYTES: u32 = 36;
const _: () = assert!(HEADER == 36, "読む大きさは見出しの大きさ");

/// FDIERROR_UNKNOWN_CABINET_VERSION。
const UNKNOWN_VERSION: u32 = 3;
/// FDIERROR_ALLOC_FAIL。
const ALLOC_FAIL: u32 = 5;

/// `FDICreate(pfnalloc, pfnfree, pfnopen, pfnread, pfnwrite, pfnclose, pfnseek, cpuType, erf)`。
pub struct Create;

impl Operation for Create {
    type Args = (CodeAt, CodeAt, CodeAt, CodeAt, CodeAt, CodeAt, CodeAt, Number, Va);
    type State<'a> = Unpacker<'a>;
    type Ask = Invoke;
    type Next = Fdi;

    fn start(_: Unpacker<'_>, (alloc, free, open, read, write, close, seek, _cpu, erf): Self::Args) -> Unpacked<Fdi> {
        if erf.get() == 0 {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        let fdi = Fdi {
            alloc: alloc.at().get(),
            free: free.at().get(),
            open: open.at().get(),
            read: read.at().get(),
            write: write.at().get(),
            close: close.at().get(),
            seek: seek.at().get(),
            erf: erf.get(),
        };
        Ok(Step::Ask(Invoke { target: fdi.alloc, args: vec![Argument::Value(handle_bytes(alloc.width()))] }, fdi))
    }

    fn resume(mut state: Unpacker<'_>, fdi: Fdi, returned: Returned) -> Unpacked<Fdi> {
        let hfdi = returned.value;
        if hfdi == 0 {
            state.report(fdi.erf, [ALLOC_FAIL, 0, 1])?;
        } else {
            state.report(fdi.erf, [0; 3])?;
            state.cabinets.opened.insert(hfdi, fdi);
        }
        Ok(Step::Done(Answer::new(hfdi)))
    }
}

/// FDIIsCabinet の pfnread の後に使うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// ERF の番地。
    erf: u32,
    /// FDICABINETINFO の番地。
    info: u32,
}

/// `FDIIsCabinet(hfdi, hf, pfdici)`。
pub struct IsCabinet;

impl Operation for IsCabinet {
    type Args = (Va, SizeT, Va);
    type State<'a> = Unpacker<'a>;
    type Ask = Invoke;
    type Next = Reading;

    fn start(state: Unpacker<'_>, (hfdi, file, info): Self::Args) -> Unpacked<Reading> {
        let fdi = state.fdi(hfdi.get())?;
        // 32 ビットに収まらないファイルの番号 (INT_PTR の負の値) は、そのまま渡す。
        let file = match u32::try_from(file.0) {
            Ok(file) => Argument::Value(file),
            Err(core::num::TryFromIntError { .. }) => Argument::LongPtr(file.0),
        };
        let args = vec![file, Argument::Block(vec![0; HEADER]), Argument::Value(HEADER_BYTES)];
        Ok(Step::Ask(Invoke { target: fdi.read, args }, Reading { erf: fdi.erf, info: info.get() }))
    }

    fn resume(mut state: Unpacker<'_>, Reading { erf, info }: Reading, returned: Returned) -> Unpacked<Reading> {
        let read = returned.blocks.first().filter(|_| returned.value == HEADER_BYTES);
        let probed = match read {
            Some(bytes) => probe(bytes),
            None => Probe::Foreign,
        };
        let found = match probed {
            Probe::Foreign => FALSE,
            Probe::Version(version) => {
                state.report(erf, [UNKNOWN_VERSION, u32::from(version), 1])?;
                FALSE
            }
            Probe::Found(header) => {
                state.write(info, &header.info())?;
                TRUE
            }
        };
        Ok(Step::Done(Answer::new(found)))
    }
}

/// FDIDestroy が置き場を返している途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Freeing {
    /// pfnfree。
    free: u32,
    /// まだ返していない置き場。
    rest: Vec<u32>,
}

/// 次の置き場を返すか、残りが無ければ TRUE。
fn free_next(free: u32, mut rest: Vec<u32>) -> Unpacked<Freeing> {
    if rest.is_empty() {
        return Ok(Step::Done(Answer::new(TRUE)));
    }
    let at = rest.remove(0);
    Ok(Step::Ask(Invoke { target: free, args: vec![Argument::Value(at)] }, Freeing { free, rest }))
}

/// `FDIDestroy(hfdi)`。
pub struct Destroy;

impl Operation for Destroy {
    type Args = (Va,);
    type State<'a> = Unpacker<'a>;
    type Ask = Invoke;
    type Next = Freeing;

    fn start(state: Unpacker<'_>, (hfdi,): Self::Args) -> Unpacked<Freeing> {
        let hfdi = hfdi.get();
        if hfdi == 0 {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        let fdi = state.fdi(hfdi)?;
        state.cabinets.opened.remove(&hfdi);
        let mut rest = state.cabinets.buffers.remove(&hfdi).map(|buffers| buffers.owned()).absent_default(Absent::NotFound);
        rest.push(hfdi);
        free_next(fdi.free, rest)
    }

    fn resume(_: Unpacker<'_>, Freeing { free, rest }: Freeing, _: Returned) -> Unpacked<Freeing> {
        free_next(free, rest)
    }
}
