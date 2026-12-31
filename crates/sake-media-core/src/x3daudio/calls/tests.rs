//! X3DAudio の関数の性質。

use sake_ordered::BTreeMap;

use proptest::prelude::*;
use sake_cpu::Cpu;
use sake_winapi::args::{Flags, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, Operation, Step};

use super::{Calculate, Initialize, X3d, X3daudioCase};
use crate::x3daudio::calculate::Setup;
use sake_winapi::portable::{DspSettingsAt, EmitterAt, ListenerAt};

/// ハンドルの番地。
const HANDLE: u32 = 0x1000;

fn memory() -> BTreeMap<u32, u8> {
    (HANDLE..).take(64).map(|at| (at, 0)).collect()
}

proptest! {
    #[test]
    fn prop_initialize_writes_the_handle(mask in any::<u32>(), speed in any::<u32>()) {
        let mut memory = memory();
        let args = (Flags(mask), SingleBits(speed), Va::new(HANDLE));
        let x87 = Initialize::<false>::start(X3d { guest: Guest::sole(&mut memory), cpu: None }, args).unwrap();
        let sse2 = Initialize::<true>::start(X3d { guest: Guest::sole(&mut memory), cpu: None }, args).unwrap();
        let value = |step| match step {
            Step::Done(answer) => answer.value,
            Step::Ask(never, ()) => match never {},
        };
        prop_assert_eq!(value(x87), HANDLE);
        prop_assert_eq!(value(sse2), 0);
        let words: [u32; 5] = Guest::sole(&mut memory).words(Va::new(HANDLE)).unwrap();
        prop_assert_eq!(words, Setup { mask, speed }.handle());
        let unwritable = Initialize::<false>::start(X3d { guest: Guest::sole(&mut memory), cpu: None }, (Flags(mask), SingleBits(0), Va::new(8)));
        prop_assert!(unwritable.is_err());
    }

    /// 例外を隠していない制御語では計算しない。
    #[test]
    fn prop_calculate_refuses_unmasked_exceptions(flags in any::<u32>()) {
        let mut memory = memory();
        let mut cpu = Cpu::new(0);
        cpu.fpu.set_control(0);
        let args = (Va::new(HANDLE), ListenerAt::narrow(Va::new(HANDLE)), EmitterAt::narrow(Va::new(HANDLE)), Flags(flags), DspSettingsAt::narrow(Va::new(HANDLE)));
        let refused = Calculate::<false>::start(X3d { guest: Guest::sole(&mut memory), cpu: Some(&mut cpu) }, args);
        prop_assert_eq!(refused, Err(Halt::Refused(X3daudioCase::MaskedOff.into())));
    }
}
