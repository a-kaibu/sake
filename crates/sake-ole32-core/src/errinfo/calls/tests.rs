use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Reserved;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Halt, KeepError, Operation, Step};
use sake_winapi::word::Word;

use super::{GetErrorInfo, Informed, Next, SetErrorInfo};
use crate::errinfo::Errors;
use crate::request::{Request, Told};

/// 情報の出力先。
const OUT: u32 = 0x10;
/// 関数の表。QueryInterface・AddRef・Release の番地は 0xA0・0xA1・0xA2。
const TABLE: u32 = 0x20;
/// 二つの情報。表の番地だけを持つ。
const OBJECTS: [u32; 2] = [0x40, 0x44];

fn thread() -> ThreadId {
    ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn memory() -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (0..0x80).map(|at| (at, 0xCC)).collect();
    let mut guest = Guest::sole(&mut memory);
    guest.write(Va::new(TABLE), &[0xA0, 0, 0, 0, 0xA1, 0, 0, 0, 0xA2, 0, 0, 0]).unwrap();
    for object in OBJECTS {
        guest.write(Va::new(object), &TABLE.to_le_bytes()).unwrap();
    }
    memory
}

/// 頼みを `query` の答えで済ませて終わりまで進め、答えと、頼みの並び (最後のエラーは 0、関数は (番地, オブジェクト)) を返す。
fn run<T>(memory: &mut BTreeMap<u32, u8>, errors: &mut Errors, args: T::Args, query: u32) -> (u32, Vec<(u32, u32)>)
where
    T: for<'a> Operation<State<'a> = Informed<'a>, Ask = Request, Next = Next>,
{
    let thread = thread();
    let mut calls = Vec::new();
    let mut step = T::start(Informed { guest: Guest::sole(memory), word: Word::Narrow, errors, thread }, args).unwrap();
    loop {
        let (ask, next) = match step {
            Step::Done(answer) => return (answer.value, calls),
            Step::Ask(ask, next) => (ask, next),
        };
        let told = match ask {
            Request::Error(KeepError(error)) => {
                calls.push((error, 0));
                Told::Kept
            }
            Request::Call(invoke) => {
                let Some(Argument::Value(object)) = invoke.args.first() else { panic!("オブジェクトの無い呼び出し") };
                calls.push((invoke.target, *object));
                Told::Returned(Returned { value: if invoke.target == 0xA0 { query } else { 7 }, blocks: Vec::new() })
            }
        };
        step = T::resume(Informed { guest: Guest::sole(memory), word: Word::Narrow, errors, thread }, next, told).unwrap();
    }
}

proptest! {
    /// 任意の順の置き換えと受け取りで、情報ごとの AddRef から Release を引いた数は、持っている情報だけ 1 で他は 0。
    #[test]
    fn held_information_is_counted_once(turns in prop::collection::vec((any::<bool>(), 0_usize..3, any::<bool>()), 0..16)) {
        let (mut memory, mut errors) = (memory(), Errors::default());
        let mut held = 0;
        let mut counts: BTreeMap<u32, i64> = BTreeMap::default();
        for (turn, (set, which, agrees)) in turns.into_iter().enumerate() {
            let query = if agrees { 0 } else { 0x8000_4002 };
            let calls = if set {
                let new = OBJECTS.get(which).copied().unwrap_or(0);
                let (answer, calls) = run::<SetErrorInfo>(&mut memory, &mut errors, (Reserved(0), Va::new(new)), query);
                prop_assert_eq!(answer, 0);
                held = new;
                calls
            } else {
                let (answer, calls) = run::<GetErrorInfo>(&mut memory, &mut errors, (Reserved(0), WordOut::narrow(Va::new(OUT))), query);
                prop_assert_eq!(answer, if held == 0 { 1 } else { query });
                if held == 0 || !agrees {
                    prop_assert_eq!(Guest::sole(&mut memory).read::<4>(Va::new(OUT)).unwrap(), [0; 4]);
                }
                if agrees {
                    held = 0;
                }
                calls
            };
            prop_assert_eq!(calls.first() == Some(&(0, 0)), turn == 0);
            for (target, object) in calls {
                let change = match target { 0xA1 => 1, 0xA2 => -1, _ => 0 };
                let count = counts.entry(object).or_default();
                *count = count.saturating_add(change);
            }
            for object in OBJECTS {
                prop_assert_eq!(counts.get(&object).copied().unwrap_or(0), i64::from(object == held));
            }
        }
    }

    /// 予約の引数が 0 でなければ、情報に触れない。
    #[test]
    fn a_reserved_argument_touches_nothing(reserved in 1_u32..) {
        let (mut memory, mut errors) = (memory(), Errors::default());
        let thread = thread();
        let state = Informed { guest: Guest::sole(&mut memory), word: Word::Narrow, errors: &mut errors, thread };
        let Ok(Step::Done(answer)) = GetErrorInfo::start(state, (Reserved(reserved), WordOut::narrow(Va::new(OUT)))) else { panic!("終わらない") };
        prop_assert_eq!(answer.value, 0x8007_0057);
        let state = Informed { guest: Guest::sole(&mut memory), word: Word::Narrow, errors: &mut errors, thread };
        let faulted = GetErrorInfo::start(state, (Reserved(reserved), WordOut::narrow(Va::new(0x1000))));
        prop_assert!(matches!(faulted, Err(Halt::Fault(_))));
        prop_assert!(errors.0.is_empty());
    }

    /// 手放すのは持っている情報だけで、触れたことを忘れるのは終わるスレッドだけ。
    #[test]
    fn only_an_ending_thread_forgets_the_touch(held in any::<u32>(), ends in any::<bool>()) {
        let mut errors = Errors::default();
        prop_assert!(errors.touch(thread()));
        errors.0.entry(thread()).or_default().replace(held);
        let given = if ends { errors.thread_ends(thread()) } else { errors.abandon(thread()) };
        prop_assert_eq!(given, (held != 0).then_some(held));
        prop_assert_eq!(errors.abandon(thread()), None);
        prop_assert_eq!(errors.touch(thread()), ends);
    }
}
