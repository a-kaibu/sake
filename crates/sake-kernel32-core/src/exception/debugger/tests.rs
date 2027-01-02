use proptest::prelude::*;
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::args::{ExceptionCode, Flags, Number};

use super::*;
use crate::codepage::CodePage;
use crate::exception::raising::{RaiseException, RaiseStatus, ReportFailure, RtlUnwind};
use crate::exception::requests::{raise_exception, raise_status, report_failure, rtl_unwind};

/// 関数の入口。
const ENTRY: u32 = 0x7000_0000;
/// 文字列の置き場。
const TEXT: u32 = 0x100;

/// 呼んだプロセス。
struct Program {
    heap: SoleHeap,
    watched: bool,
}

impl Raising for Program {
    fn heap(&mut self) -> &mut dyn Blocks {
        &mut self.heap
    }

    fn entry(&self) -> Va {
        Va::new(ENTRY)
    }

    fn watched(&self) -> bool {
        self.watched
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }
}

/// `text` を `at` に渡したときの、ANSI と UTF-16 の関数の一手。
fn called<L: for<'a> Leave<Args = (Va,), State<'a> = &'a mut dyn Raising>>(program: &mut Program, at: u32, text: &[u8]) -> Result<Turn, Halt> {
    program.heap.guest().write(Va::new(TEXT), text)?;
    L::leave(program, (Va::new(at),))
}

proptest! {
    /// 見るハンドラがあれば、どの文字列も終わりの 0 まで渡り、NULL は空の文字列になる。無ければ何も取らずに戻る。
    #[test]
    fn a_watched_string_is_shown_whole(text in "[ -~]{0,40}", null: bool, watched: bool) {
        let narrow = [text.as_bytes(), &[0]].concat();
        let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let (at, said) = if null { (0, [0].as_slice()) } else { (TEXT, narrow.as_slice()) };
        for encoded in [None, Some(&wide)] {
            let mut program = Program { heap: SoleHeap::new(), watched };
            let turn = match encoded {
                None => called::<OutputDebugStringA>(&mut program, at, &narrow)?,
                Some(wide) => called::<OutputDebugStringW>(&mut program, at, wide)?,
            };
            if !watched {
                prop_assert_eq!(turn, Step::Done(Answer::new(0)));
                prop_assert!(program.heap.blocks.is_empty());
                continue;
            }
            let Step::Ask(Departure::Deliver(Request::Print(printed)), ()) = turn else { return Err(TestCaseError::fail("例外を配らない")) };
            prop_assert_eq!(printed.address, ENTRY + RAISE_SITE);
            prop_assert_eq!(program.heap.read(Va::new(printed.ansi.at), printed.ansi.count), said);
            prop_assert_eq!(program.heap.blocks.keys().copied().collect::<Vec<_>>(), printed.held.into_iter().collect::<Vec<_>>());
            prop_assert_eq!(printed.wide.is_some(), encoded.is_some());
            if let Some(shown) = printed.wide {
                let expected: Vec<u8> = said.iter().flat_map(|byte| [*byte, 0]).collect();
                prop_assert_eq!(program.heap.read(Va::new(shown.at), shown.count.saturating_mul(2)), expected);
            }
        }
    }

    /// 例外を起こす関数と巻き戻す関数は、入口の番地から作った求めをそのまま配る。
    #[test]
    fn raising_delivers_what_was_asked(code: u32, flags: u32, value: u32) {
        let mut program = Program { heap: SoleHeap::new(), watched: false };
        let (code, null) = (ExceptionCode(code), Va::new(0));
        let raised = (code, Flags(flags), Number(value), null);
        prop_assert_eq!(RaiseException::leave(&mut program, raised)?, away(Departure::Deliver(raise_exception(program.heap.guest(), Va::new(ENTRY), raised)?)));
        prop_assert_eq!(RaiseStatus::leave(&mut program, (code,))?, away(Departure::Deliver(raise_status(Va::new(ENTRY), code))));
        prop_assert_eq!(ReportFailure::leave(&mut program, (code, Va::new(value)))?, away(Departure::Deliver(report_failure(Va::new(ENTRY), (code, Va::new(value))))));
        let unwound = (Va::new(value), null, null, Number(flags));
        prop_assert_eq!(RtlUnwind::leave((), unwound)?, away(Departure::Deliver(rtl_unwind(unwound))));
    }
}
