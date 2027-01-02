use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::portable::Portable as _;
use sake_winapi::word::Word;

use super::*;

pub(crate) const OUT: u32 = 0x2000;
pub(crate) const NAME: u32 = 0x2010;
const PRIMARY: u32 = 0x0001_0001;

/// 工場は 1。NLS の答えは決まった一つ。
pub(crate) struct Held(pub(crate) Found);

impl Table for Held {
    fn is_factory(&self, ComObject(this): ComObject) -> bool {
        this == 1
    }

    fn find_name(&mut self, _: &[u16]) -> Found {
        self.0
    }
}

pub(crate) fn memory() -> BTreeMap<u32, u8> {
    (OUT..OUT + 0x80).map(|at| (at, 0xAA)).collect()
}

pub(crate) fn makers<'a>(table: &'a mut Held, memory: &'a mut BTreeMap<u32, u8>) -> Makers<'a> {
    Makers { table, primary: PRIMARY, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

pub(crate) fn out() -> WordOut {
    WordOut::from_slot(u64::from(OUT), Word::Narrow).unwrap()
}

pub(crate) fn asked(step: Result<Step<Wanted, Made>, Halt>) -> Result<Wanted, u32> {
    match step.unwrap() {
        Step::Ask(wanted, _) => Ok(wanted),
        Step::Done(answer) => Err(answer.value),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_machine_values_are_wanted(this in 0_u32..3, monitor in prop_oneof![Just(0), Just(PRIMARY), any::<u32>()]) {
        let (mut table, mut memory) = (Held(Found::Exact), memory());
        let step = CreateRenderingParams::start(makers(&mut table, &mut memory), (ComObject(this), out()));
        prop_assert_eq!(step.is_ok(), this == 1);
        let step = CreateMonitorRenderingParams::start(makers(&mut table, &mut memory), (ComObject(1), Hmonitor(monitor), out()));
        let expected = match monitor {
            0 => Wanted::Params(Work::Params, MACHINE),
            PRIMARY => Wanted::Params(Work::Monitor, MACHINE),
            _ => Wanted::Thrown(Some(WinError::INVALID_MONITOR_HANDLE)),
        };
        prop_assert_eq!(asked(step), Ok(expected));
    }

    #[test]
    fn the_given_values_are_wanted(gamma: u32, level: u32, mode in 0_u32..9) {
        let (mut table, mut memory) = (Held(Found::Exact), memory());
        let args = (ComObject(1), SingleBits(gamma), SingleBits(0), SingleBits(level), EnumNumber(0), EnumNumber(mode), out());
        let step = CreateCustom::<First>::start(makers(&mut table, &mut memory), args);
        let given = Params { gamma, contrast: 0, gray: real::ONE, level, geometry: 0, mode, fit: 0 };
        let expected = if given.accepted(Modes::Old) { Ok(Wanted::Params(Work::Params, given)) } else { Err(E_INVALIDARG) };
        prop_assert_eq!(asked(step), expected);
        let fitted = (ComObject(1), SingleBits(gamma), SingleBits(0), SingleBits(0), SingleBits(level), EnumNumber(0), EnumNumber(mode), EnumNumber(1), out());
        let all = Params { gamma, contrast: 0, gray: 0, level, geometry: 0, mode, fit: 1 };
        let newest = asked(CreateCustom::<Downsampled>::start(makers(&mut table, &mut memory), fitted));
        prop_assert_eq!(newest.is_ok(), all.accepted(Modes::New));
        let older = asked(CreateCustom::<Grid>::start(makers(&mut table, &mut memory), fitted));
        prop_assert_eq!(older.is_ok(), all.accepted(Modes::Old));
    }

    #[test]
    fn the_fallback_is_wanted_of_a_factory(this in 0_u32..3) {
        let (mut table, mut memory) = (Held(Found::Exact), memory());
        let step = GetSystemFontFallback::start(makers(&mut table, &mut memory), (ComObject(this), out()));
        prop_assert_eq!(matches!(step, Ok(Step::Ask(Wanted::Fallback(_), _))), this == 1);
    }

    #[test]
    fn the_analyzer_is_wanted_of_a_factory(this in 0_u32..3) {
        let (mut table, mut memory) = (Held(Found::Exact), memory());
        let step = CreateTextAnalyzer::start(makers(&mut table, &mut memory), (ComObject(this), out()));
        prop_assert_eq!(matches!(step, Ok(Step::Ask(Wanted::Analyzer, _))), this == 1);
    }

    #[test]
    fn the_interop_is_wanted_of_a_factory(this in 0_u32..3) {
        let (mut table, mut memory) = (Held(Found::Exact), memory());
        let step = GetGdiInterop::start(makers(&mut table, &mut memory), (ComObject(this), out()));
        prop_assert_eq!(matches!(step, Ok(Step::Ask(Wanted::Interop(_), _))), this == 1);
    }
}
