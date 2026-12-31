//! 取り消しの関数の性質。

use proptest::prelude::*;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Cancelling, cancel_io, cancel_io_ex};
use crate::handles::Object;

struct One {
    object: Option<Object>,
    pending: usize,
}

impl Cancelling for One {
    fn object(&self, _: Handle) -> Option<Object> {
        self.object
    }

    fn cancel_own(&mut self, _: Handle) -> Result<usize, Halt> {
        Ok(self.pending)
    }

    fn cancel_requests(&mut self, _: Handle, _: Option<Va>) -> Result<usize, Halt> {
        Ok(self.pending)
    }
}

proptest! {
    #[test]
    fn cancelling_answers_by_the_object(file in any::<bool>(), pending in 0_usize..3, overlapped in any::<u32>()) {
        let object = file.then_some(Object::Null);
        let mut state = One { object, pending };
        let failed = |halt: Halt| TestCaseError::fail(format!("{halt:?}"));
        let own = cancel_io(&mut state, (Handle(4),)).map_err(failed)?;
        prop_assert_eq!(own.value == 1, file);
        prop_assert_eq!(own.error, (!file).then_some(WinError::INVALID_HANDLE));
        let some = cancel_io_ex(&mut state, (Handle(4), Va::new(overlapped))).map_err(failed)?;
        let expected = match (pending, file) {
            (0, true) => Some(WinError::NOT_FOUND),
            (0, false) => Some(WinError::INVALID_HANDLE),
            _ => None,
        };
        prop_assert_eq!(some.error, expected);
        prop_assert_eq!(some.value == 1, pending > 0);
    }
}
