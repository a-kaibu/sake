use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Companions, Entering, co_initialize, co_initialize_ex, ole_initialize, ro_initialize};
use crate::coinit::{Apartment, Com, Counts, Entered, OleRelease, ole_release, release_step};
use crate::errinfo::Errors;

/// 初めて入った種類の並び。
#[derive(Default)]
struct Loaded(Vec<Apartment>);

impl Companions for Loaded {
    fn entered(&mut self, apartment: Apartment) {
        self.0.push(apartment);
    }

    fn unmeasured(&mut self) {}
}

/// 一回の呼び出し。
#[derive(Clone, Copy, Debug)]
enum Turn {
    Plain,
    Ex(u32),
    Ole,
    Runtime(u32),
    Leave,
}

fn turn() -> impl Strategy<Value = Turn> {
    prop_oneof![
        Just(Turn::Plain),
        prop::sample::select(vec![0_u32, 2, 6]).prop_map(Turn::Ex),
        Just(Turn::Ole),
        (0_u32..3).prop_map(Turn::Runtime),
        Just(Turn::Leave),
    ]
}

proptest! {
    /// 複数のスレッドのアパートメントが居るかは、入っているスレッドの種類だけで決まる。
    #[test]
    fn one_multi_thread_is_enough(threads in prop::collection::vec(any::<bool>(), 0..5)) {
        let mut com = Com::default();
        for (serial, multi) in (1_u64..).zip(&threads) {
            let apartment = if *multi { Apartment::Multi } else { Apartment::Single };
            com.entered.insert(ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(serial)), Entered { apartment, count: NonZeroU32::MIN });
        }
        prop_assert_eq!(com.has_multi(), threads.contains(&true));
    }

    /// 任意の順の初期化と解放で、種類は初めての呼び出しが決め、答えと回数は (種類, 回数) の単純な模型と一致する。
    #[test]
    fn a_thread_counts_its_apartment(turns in prop::collection::vec(turn(), 0..24)) {
        let thread = ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let (mut com, mut errors, mut ole_used, mut loaded) = (Com::default(), Errors::default(), false, Loaded::default());
        let (mut model, mut ole, mut entries): (Option<(Apartment, u32)>, u32, Vec<Apartment>) = (None, 0, Vec::new());
        for turn in turns {
            let state = Entering { com: &mut com, errors: &mut errors, ole_used: &mut ole_used, companions: &mut loaded, thread };
            let null = Va::new(0);
            let (wanted, made) = match turn {
                Turn::Plain => (Some(Apartment::Single), co_initialize(state, (null,))),
                Turn::Ex(flags) => (Some(if flags == 0 { Apartment::Multi } else { Apartment::Single }), co_initialize_ex(state, (null, Flags(flags)))),
                Turn::Ole => (Some(Apartment::Single), ole_initialize(state, (null,))),
                Turn::Runtime(kind) => {
                    let wanted = [Apartment::Single, Apartment::Multi].get(usize::try_from(kind).unwrap()).copied();
                    (wanted, ro_initialize(state, (Flags(kind),)))
                }
                Turn::Leave => {
                    if let Some(entered) = com.entered.remove(&thread) && let Some(left) = release_step(entered) {
                        com.entered.insert(thread, left);
                    }
                    model = model.and_then(|(apartment, count)| Some((apartment, count.checked_sub(1).filter(|left| *left != 0)?)));
                    continue;
                }
            };
            let first = Some(WinError::SUCCESS);
            match (wanted, model) {
                (Some(wanted), None) => {
                    let answer = made.unwrap();
                    prop_assert_eq!((answer.value, answer.error), (0, first));
                    model = Some((wanted, 1));
                    entries.push(wanted);
                    ole = ole.saturating_add(u32::from(matches!(turn, Turn::Ole)));
                }
                (Some(wanted), Some((apartment, count))) if wanted == apartment => {
                    let answer = made.unwrap();
                    prop_assert_eq!((answer.value, answer.error), (1, None));
                    model = Some((apartment, count.saturating_add(1)));
                    ole = ole.saturating_add(u32::from(matches!(turn, Turn::Ole)));
                }
                (Some(_), Some(_)) if matches!(turn, Turn::Plain | Turn::Ole) => prop_assert!(matches!(made, Err(Halt::Refused(_)))),
                (Some(_), Some(_)) => {
                    let answer = made.unwrap();
                    prop_assert_eq!((answer.value, answer.error), (0x8001_0106, None));
                }
                (None, None) => {
                    let answer = made.unwrap();
                    prop_assert_eq!((answer.value, answer.error), (0x8007_0057, first));
                }
                (None, Some(_)) => prop_assert!(matches!(made, Err(Halt::Refused(_)))),
            }
            prop_assert_eq!(com.count(thread), model.map_or(0, |(_, count)| count));
            prop_assert_eq!(com.initialized(thread), model.is_some());
            prop_assert_eq!(com.ole.get(&thread).copied().unwrap_or(0), ole);
            prop_assert_eq!(ole_used, ole != 0);
            let release = ole_release(Counts { ole, com: com.count(thread) });
            prop_assert_eq!(release.is_ok_and(|release| release == OleRelease::Release), ole != 0);
        }
        prop_assert_eq!(loaded.0, entries);
    }

    /// oleaut32 が一度でも読み込まれていれば、その後の終わりは最後のエラーを 0 にする。GUID は呼ぶごとに違い、最初の作成は一度だけ。
    #[test]
    fn the_process_remembers_its_past(present in prop::collection::vec(any::<bool>(), 1..8)) {
        let mut com = Com::default();
        let mut seen = false;
        let mut made = Vec::new();
        for (turn, present) in present.into_iter().enumerate() {
            seen |= present;
            prop_assert_eq!(com.uninitialized_error(present), if seen { WinError::SUCCESS } else { WinError::MOD_NOT_FOUND });
            prop_assert_eq!(com.first_activation(), turn == 0);
            let guid = com.next_guid();
            prop_assert!(!made.contains(&guid));
            made.push(guid);
        }
    }
}
