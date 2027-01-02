use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::Number;
use sake_winapi::portable::{CodeAt, Portable as _};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::*;

#[derive(Default)]
struct Fake {
    filter: u32,
    vectored: Vectored,
}

impl Handlers for Fake {
    fn top_filter(&mut self) -> &mut u32 {
        &mut self.filter
    }

    fn vectored(&mut self) -> &mut Vectored {
        &mut self.vectored
    }
}

fn ran(answer: Result<Answer, Halt>) -> Result<u32, TestCaseError> {
    answer.map(|answer| answer.value).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))
}

fn code(at: u32) -> Result<CodeAt, TestCaseError> {
    CodeAt::from_slot(u64::from(at), Word::Narrow).map_err(|lost| TestCaseError::fail(format!("{lost:?}")))
}

proptest! {
    #[test]
    fn the_previous_filter_is_returned(first: u32, second: u32) {
        let mut state = Fake::default();
        prop_assert_eq!(ran(set_unhandled_exception_filter(&mut state, (code(first)?,)))?, 0);
        prop_assert_eq!(ran(set_unhandled_exception_filter(&mut state, (code(second)?,)))?, first);
    }

    #[test]
    fn a_handler_is_removed_once_from_its_own_list(first: u32, handler: u32) {
        let mut state = Fake::default();
        let exception = ran(add_vectored_exception_handler(&mut state, (Number(first), code(handler)?)))?;
        let continued = ran(add_vectored_continue_handler(&mut state, (Number(first), Va::new(handler))))?;
        prop_assert_ne!(exception, continued);
        prop_assert_eq!(ran(remove_vectored_continue_handler(&mut state, (Va::new(exception),)))?, FALSE);
        prop_assert_eq!(ran(remove_vectored_exception_handler(&mut state, (Va::new(exception),)))?, TRUE);
        prop_assert_eq!(ran(remove_vectored_exception_handler(&mut state, (Va::new(exception),)))?, FALSE);
        prop_assert_eq!(ran(remove_vectored_continue_handler(&mut state, (Va::new(continued),)))?, TRUE);
    }

    #[test]
    fn the_filter_decides_an_unhandled_exception(filter in 1u32.., pointers: u32, value: u32) {
        let mut state = Fake::default();
        prop_assert_eq!(UnhandledExceptionFilter::start(&mut state, (Va::new(pointers),))?, Step::Done(Answer::new(1)));
        state.filter = filter;
        prop_assert_eq!(UnhandledExceptionFilter::start(&mut state, (Va::new(pointers),))?, Step::Ask(Invoke { target: filter, args: vec![Argument::Value(pointers)] }, ()));
        let answer = UnhandledExceptionFilter::resume(&mut state, (), Returned { value, blocks: Vec::new() })?;
        prop_assert_eq!(answer, Step::Done(Answer::new(if value == u32::MAX { value } else { 1 })));
    }
}
