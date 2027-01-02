//! 装置の数と分解能の要求の性質。

use proptest::prelude::*;
use sake_winapi::args::{FromArg, Millis};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Operation, Step};

use super::{BeginPeriod, Counting, EndPeriod, RequestPeriod, WithdrawPeriod, midi_in_get_num_devs, wave_in_get_num_devs, wave_out_get_num_devs};

proptest! {
    /// 最後のエラーを 0 にするのは、装置を開いたことの無いプロセスの初めの問い合わせだけ。
    #[test]
    fn prop_only_the_first_count_clears_the_error(next in prop_oneof![Just(0_u32), any::<u32>()], speakers: bool, asks in proptest::collection::vec(any::<bool>(), 1..6)) {
        let mut counted = false;
        for (at, input) in asks.into_iter().enumerate() {
            let state = Counting { counted: &mut counted, next, speakers };
            let answer = if input { wave_in_get_num_devs(state, ()) } else { wave_out_get_num_devs(state, ()) }.unwrap();
            prop_assert_eq!(answer.value, u32::from(!input && speakers));
            prop_assert_eq!(answer.error, (at == 0 && next == 0).then_some(WinError::SUCCESS));
        }
    }

    /// midiIn の装置は無い。
    #[test]
    fn prop_there_is_no_midi_input(_seed: u8) {
        prop_assert_eq!(midi_in_get_num_devs((), ()).unwrap(), Answer::new(0));
    }

    /// 範囲の中の分解能だけを数え、外は TIMERR_NOCANDO。
    #[test]
    fn prop_periods_in_range_are_asked(period in prop_oneof![0_u32..3, 999_999_u32..1_000_003, any::<u32>()], counted: bool) {
        let inside = (1..=1_000_000).contains(&period);
        let begun = BeginPeriod::start((), (Millis::from_arg(period),)).unwrap();
        let ended = EndPeriod::start((), (Millis::from_arg(period),)).unwrap();
        match (begun, ended) {
            (Step::Ask(RequestPeriod(asked), ()), Step::Ask(WithdrawPeriod(withdrawn), ())) => {
                prop_assert!(inside && asked.get() == period && withdrawn.get() == period);
                prop_assert_eq!(BeginPeriod::resume((), (), counted).is_ok(), counted);
                prop_assert_eq!(EndPeriod::resume((), (), counted).unwrap(), Step::Done(Answer::new(if counted { 0 } else { 97 })));
            }
            (begun, ended) => {
                prop_assert!(!inside);
                prop_assert_eq!((begun, ended), (Step::Done(Answer::new(97)), Step::Done(Answer::new(97))));
            }
        }
    }
}
