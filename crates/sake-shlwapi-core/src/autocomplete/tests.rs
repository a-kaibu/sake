//! SHAutoComplete の性質: 測った形だけが答える。

use proptest::prelude::{ProptestConfig, any, prop_assert_eq, proptest};
use sake_winapi::args::{Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Operation, Step};

use super::{AutoComplete, E_OUTOFMEMORY, Found, Probe, SHACF_FILESYS_ONLY};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn only_the_measured_shape_answers(flags in any::<u32>(), measured: bool, edit: bool, com: bool) {
        let flags = if measured { SHACF_FILESYS_ONLY } else { flags };
        prop_assert_eq!(AutoComplete::start((), (Hwnd(7), Number(flags))), Ok(Step::Ask(Probe(Hwnd(7)), flags)));
        let step = AutoComplete::resume((), flags, Found { edit, com });
        let answers = flags == SHACF_FILESYS_ONLY && edit && !com;
        prop_assert_eq!(step.is_ok(), answers);
        if answers {
            prop_assert_eq!(step, Ok(Step::Done(Answer::fail(WinError::TOO_MANY_POSTS, E_OUTOFMEMORY))));
        }
    }
}
