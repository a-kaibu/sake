use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Number};
use sake_winapi::portable::{CodeAt, SizeT};
use sake_winapi::guest::{Guest, Memory, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Cabinets, Copy, Create, Destroy, IsCabinet, Unpacker};
use crate::header::{HEADER, Probe, probe};

/// ERF を置く番地。
const ERF: u32 = 0x1000;
/// FDICABINETINFO を置く番地。
const INFO: u32 = 0x2000;

fn state<'a>(cabinets: &'a mut Cabinets, memory: &'a mut BTreeMap<u32, u8>) -> Unpacker<'a> {
    Unpacker { cabinets, guest: Guest::sole(memory) }
}

/// 読み書きできる `from` からの `len` バイト。
fn mapped(memory: &mut BTreeMap<u32, u8>, from: u32, len: u32) {
    memory.extend((from..from.wrapping_add(len)).map(|at| (at, 0xCC)));
}

fn word(memory: &mut BTreeMap<u32, u8>, at: u32) -> u32 {
    let mut bytes = [0; 4];
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    memory.load(process, Va::new(at), &mut bytes).unwrap();
    u32::from_le_bytes(bytes)
}

fn erf(memory: &mut BTreeMap<u32, u8>) -> [u32; 3] {
    [ERF, ERF.wrapping_add(4), ERF.wrapping_add(8)].map(|at| word(memory, at))
}

fn returned(value: u32, blocks: Vec<Vec<u8>>) -> Returned {
    Returned { value, blocks }
}

fn done<N: core::fmt::Debug>(step: Result<Step<Invoke, N>, Halt>) -> u32 {
    match step {
        Ok(Step::Done(Answer { value, .. })) => value,
        other => panic!("終わらない: {other:?}"),
    }
}

/// pfnalloc が `hfdi` を返した FDICreate。
fn created(cabinets: &mut Cabinets, memory: &mut BTreeMap<u32, u8>, functions: [u32; 7], hfdi: u32) -> u32 {
    let [alloc, free, open, read, write, close, seek] = functions.map(|at| CodeAt::narrow(Va::new(at)));
    let args = (alloc, free, open, read, write, close, seek, Number(1), Va::new(ERF));
    let Ok(Step::Ask(call, next)) = Create::start(state(cabinets, memory), args) else { panic!("pfnalloc を呼ばない") };
    assert_eq!(call, Invoke { target: functions[0], args: vec![Argument::Value(0x804)] });
    done(Create::resume(state(cabinets, memory), next, returned(hfdi, Vec::new())))
}

proptest! {
    /// pfnalloc の戻りが HFDI になり、NULL は ERF が FDIERROR_ALLOC_FAIL。
    #[test]
    fn create_answers_what_alloc_returned(functions in any::<[u32; 7]>(), hfdi in any::<u32>()) {
        let (mut cabinets, mut memory) = (Cabinets::default(), BTreeMap::new());
        mapped(&mut memory, ERF, 12);
        prop_assert_eq!(created(&mut cabinets, &mut memory, functions, hfdi), hfdi);
        prop_assert_eq!(erf(&mut memory), if hfdi == 0 { [5, 0, 1] } else { [0, 0, 0] });
        prop_assert_eq!(cabinets.opened.contains_key(&hfdi), hfdi != 0);
    }

    /// FDIDestroy は HFDI を pfnfree で返して TRUE にし、二度目は扱わない。
    #[test]
    fn destroy_returns_the_handle_once(functions in any::<[u32; 7]>(), hfdi in 1_u32..) {
        let (mut cabinets, mut memory) = (Cabinets::default(), BTreeMap::new());
        mapped(&mut memory, ERF, 12);
        created(&mut cabinets, &mut memory, functions, hfdi);
        let Ok(Step::Ask(call, next)) = Destroy::start(state(&mut cabinets, &mut memory), (Va::new(hfdi),)) else { panic!("pfnfree を呼ばない") };
        prop_assert_eq!(call, Invoke { target: functions[1], args: vec![Argument::Value(hfdi)] });
        prop_assert_eq!(done(Destroy::resume(state(&mut cabinets, &mut memory), next, returned(0, Vec::new()))), 1);
        prop_assert!(matches!(Destroy::start(state(&mut cabinets, &mut memory), (Va::new(hfdi),)), Err(Halt::Refused(_))));
    }

    /// FDIIsCabinet の答えと書き込みは、読んだ中身の見出しの判定どおり。
    #[test]
    fn is_cabinet_follows_the_header(
        bytes in proptest::collection::vec(any::<u8>(), HEADER),
        magic in any::<bool>(),
        count in prop_oneof![Just(36_u32), 0_u32..40],
    ) {
        let mut bytes = bytes;
        if magic {
            bytes.splice(..4, *b"MSCF");
        }
        let (mut cabinets, mut memory) = (Cabinets::default(), BTreeMap::new());
        mapped(&mut memory, ERF, 12);
        mapped(&mut memory, INFO, 64);
        created(&mut cabinets, &mut memory, [1, 2, 3, 4, 5, 6, 7], 0x500);
        let start = IsCabinet::start(state(&mut cabinets, &mut memory), (Va::new(0x500), SizeT(9), Va::new(INFO)));
        let Ok(Step::Ask(call, next)) = start else { panic!("pfnread を呼ばない") };
        prop_assert_eq!(call.target, 4);
        let answer = done(IsCabinet::resume(state(&mut cabinets, &mut memory), next, returned(count, vec![bytes.clone()])));
        let expected = if count == 36 { probe(&bytes) } else { Probe::Foreign };
        prop_assert_eq!(answer, u32::from(matches!(expected, Probe::Found(_))));
        let reported = if let Probe::Version(version) = expected { [3, u32::from(version), 1] } else { [0, 0, 0] };
        prop_assert_eq!(erf(&mut memory), reported);
    }

    /// 開いていない HFDI は扱わず、NULL の HFDI は何も呼ばずに FALSE。
    #[test]
    fn unopened_handles(hfdi in any::<u32>()) {
        let (mut cabinets, mut memory) = (Cabinets::default(), BTreeMap::new());
        let null = Va::new(0);
        let code = CodeAt::narrow(null);
        let copy = Copy::start(state(&mut cabinets, &mut memory), (Va::new(hfdi), null, null, Flags(0), code, code, SizeT(0)));
        let destroy = Destroy::start(state(&mut cabinets, &mut memory), (Va::new(hfdi),));
        if hfdi == 0 {
            prop_assert_eq!(done(copy), 0);
            prop_assert_eq!(done(destroy), 0);
        } else {
            prop_assert!(matches!(copy, Err(Halt::Refused(_))));
            prop_assert!(matches!(destroy, Err(Halt::Refused(_))));
        }
    }

    /// FDICopy の初めは書庫を pfnopen で開く。長すぎる名前は扱わない。
    #[test]
    fn copy_starts_by_allocating(len in 0_u32..600) {
        let (mut cabinets, mut memory) = (Cabinets::default(), BTreeMap::new());
        mapped(&mut memory, ERF, 12);
        mapped(&mut memory, 0x500, 0x804);
        created(&mut cabinets, &mut memory, [1, 2, 3, 4, 5, 6, 7], 0x500);
        let (path, name) = (0x3000, 0x4000);
        mapped(&mut memory, path, len.wrapping_add(1));
        memory.insert(path.wrapping_add(len), 0);
        memory.insert(name, 0);
        for at in path..path.wrapping_add(len) {
            memory.insert(at, b'a');
        }
        let args = (Va::new(0x500), Va::new(name), Va::new(path), Flags(0), CodeAt::narrow(Va::new(8)), CodeAt::narrow(Va::new(0)), SizeT(0));
        match Copy::start(state(&mut cabinets, &mut memory), args) {
            Ok(Step::Ask(call, _)) => {
                prop_assert!(len < 0x200);
                prop_assert_eq!(call.target, 3);
            }
            Err(Halt::Refused(_)) => prop_assert!(len >= 0x200),
            other => prop_assert!(false, "{other:?}"),
        }
    }
}
