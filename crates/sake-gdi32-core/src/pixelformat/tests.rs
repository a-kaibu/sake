use proptest::prelude::*;
use sake_winapi::args::{DataLength, Hdc, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Operation, Step};

use super::*;

proptest! {
    /// 引数は順のまま同じ名前の入口へ渡り、入口の返した値がそのまま答えになる。
    #[test]
    fn a_call_is_forwarded_and_its_value_answered([dc, index, size, out]: [u32; 4], value: u32) {
        let args = (Hdc(dc), Index(index), DataLength(size), Va::new(out));
        let step = DescribePixelFormat::start((), args);
        let fits = matches!(step, Ok(Step::Ask(Forward { entry: "DescribePixelFormat", words }, _)) if words == [dc, index, size, out]);
        prop_assert!(fits);
        let step = SetPixelFormat::start((), (Hdc(dc), Index(index), Va::new(out)));
        let fits = matches!(step, Ok(Step::Ask(Forward { entry: "SetPixelFormat", words }, _)) if words == [dc, index, out]);
        prop_assert!(fits);
        let step = ChoosePixelFormat::start((), (Hdc(dc), Va::new(out)));
        let fits = matches!(step, Ok(Step::Ask(Forward { entry: "ChoosePixelFormat", words }, _)) if words == [dc, out]);
        prop_assert!(fits);
        let step = GetPixelFormat::start((), (Hdc(dc),));
        let fits = matches!(step, Ok(Step::Ask(Forward { entry: "GetPixelFormat", words }, _)) if words == [dc]);
        prop_assert!(fits);
        let step = SwapBuffers::start((), (Hdc(dc),));
        let fits = matches!(step, Ok(Step::Ask(Forward { entry: "SwapBuffers", words }, _)) if words == [dc]);
        prop_assert!(fits);
        let answered = matches!(SwapBuffers::resume((), 0, value), Ok(Step::Done(answer)) if answer == Answer::new(value));
        prop_assert!(answered);
    }
}
