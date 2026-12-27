use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{CodeAt, HandleOut, TraceHandle};
use sake_winapi::step::Answer;

use super::*;

const BUFFER: u32 = 0x1000;
const GUIDS: u32 = 0x2000;
const OUT: u32 = 0x3000;

fn process() -> ProcessId {
    let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
    kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap().0
}

fn memory() -> BTreeMap<u32, u8> {
    (BUFFER..BUFFER + 0x3000).map(|at| (at, 0)).collect()
}

fn registered(providers: &mut Providers, memory: &mut BTreeMap<u32, u8>, pointers: [u32; 3], count: u32) -> Answer {
    let [request, control, out] = pointers.map(Va::new);
    let tracer = Tracer { providers, guest: Guest::new(memory, process()) };
    register_trace_guids(tracer, (CodeAt::narrow(request), Va::new(0), control, Number(count), HandleOut::narrow(Va::new(GUIDS)), Va::new(0), Va::new(0), out)).unwrap()
}

fn register(providers: &mut Providers, memory: &mut BTreeMap<u32, u8>, count: u32) -> u64 {
    assert_eq!(registered(providers, memory, [1, BUFFER, OUT], count), Answer::new(0));
    u64::from_le_bytes(Guest::new(memory, process()).read(Va::new(OUT)).unwrap())
}

fn tracer<'a>(providers: &'a mut Providers, memory: &'a mut BTreeMap<u32, u8>) -> Tracer<'a> {
    Tracer { providers, guest: Guest::new(memory, process()) }
}

proptest! {
    #[test]
    fn registrations_are_not_loggers(made in 1_usize..20) {
        let (mut providers, mut memory) = (Providers::default(), memory());
        let mut seen = Vec::new();
        for _ in 0..made {
            let handle = register(&mut providers, &mut memory, 0);
            prop_assert!(handle != 0 && !seen.contains(&handle) && !is_logger(handle));
            seen.push(handle);
        }
    }

    #[test]
    fn every_guid_gets_its_own_handle(count in 0_u32..16) {
        let (mut providers, mut memory) = (Providers::default(), memory());
        register(&mut providers, &mut memory, count);
        let mut guest = Guest::new(&mut memory, process());
        let mut handles: Vec<u32> = (0..count).map(|index| u32::from_le_bytes(guest.read(Va::new(index.wrapping_mul(8).wrapping_add(GUIDS + 4))).unwrap())).collect();
        prop_assert!(!handles.contains(&0));
        handles.sort_unstable();
        handles.dedup();
        prop_assert_eq!(handles.len(), usize::try_from(count).unwrap());
    }

    #[test]
    fn a_missing_pointer_registers_nothing(missing in 0_usize..3, count in 0_u32..4) {
        let (mut providers, mut memory) = (Providers::default(), memory());
        let mut pointers = [1, BUFFER, OUT];
        pointers[missing] = 0;
        let before = memory.clone();
        prop_assert_eq!(registered(&mut providers, &mut memory, pointers, count), Answer::fail(WinError::code::<0x57>(), 0x57));
        prop_assert_eq!(memory, before);
        prop_assert!(providers.live.is_empty());
    }

    #[test]
    fn a_registration_ends_once(other: u64) {
        let (mut providers, mut memory) = (Providers::default(), memory());
        let handle = register(&mut providers, &mut memory, 0);
        let mut end = |handle| unregister_trace_guids(tracer(&mut providers, &mut memory), (TraceHandle(handle),)).unwrap();
        let invalid = Answer::fail(WinError::code::<6>(), 6);
        if other != handle {
            prop_assert_eq!(end(other), invalid);
        }
        prop_assert_eq!(end(handle), Answer::new(0));
        prop_assert_eq!(end(handle), invalid);
    }

    #[test]
    fn the_handle_carries_level_and_flags(id in 0_u64..0x50, level: u8, flags: u32) {
        let (mut providers, mut memory) = (Providers::default(), memory());
        let handle = TraceHandle(u64::from(flags) << 32 | u64::from(level) << 16 | id);
        let got_level = get_trace_enable_level(tracer(&mut providers, &mut memory), (handle,)).unwrap();
        let got_flags = get_trace_enable_flags(tracer(&mut providers, &mut memory), (handle,)).unwrap();
        if handle.0 == 0 {
            prop_assert_eq!((got_level, got_flags), (no_logger(), no_logger()));
        } else {
            prop_assert_eq!((got_level, got_flags), (Answer::new(u32::from(level)), Answer::new(flags)));
        }
        let outside = TraceHandle(handle.0 & !0xFFFF | id.wrapping_add(LOGGERS));
        prop_assert_eq!(get_trace_enable_level(tracer(&mut providers, &mut memory), (outside,)).unwrap(), no_logger());
    }

    #[test]
    fn an_event_goes_nowhere(handle: u64, event: u32, made in 1_usize..300) {
        let (mut providers, mut memory) = (Providers::default(), memory());
        let mut send = |handle, event| trace_event(tracer(&mut providers, &mut memory), (TraceHandle(handle), Va::new(event))).unwrap();
        let expected = if event == 0 { 0x57 } else if handle >> 24 & 1 == 1 { 0x1069 } else { 6 };
        prop_assert_eq!(send(handle, event), Answer::new(expected));
        for _ in 0..made {
            let live = register(&mut providers, &mut memory, 0);
            prop_assert_eq!(trace_event(tracer(&mut providers, &mut memory), (TraceHandle(live), Va::new(1))).unwrap(), Answer::new(6));
        }
    }

    #[test]
    fn the_logger_comes_from_the_header(size in 0_u32..100, context: u64) {
        let (mut providers, mut memory) = (Providers::default(), memory());
        let mut guest = Guest::new(&mut memory, process());
        guest.write(Va::new(BUFFER), &size.to_le_bytes()).unwrap();
        guest.write(Va::new(BUFFER + 8), &context.to_le_bytes()).unwrap();
        let got = get_trace_logger_handle(tracer(&mut providers, &mut memory), (HandleOut::narrow(Va::new(BUFFER)),)).unwrap();
        let expected = if size < 48 { Answer::wide(Some(WinError::code::<0x18>()), u64::from(u32::MAX)) } else { Answer::wide(None, context) };
        prop_assert_eq!(got, expected);
        let null = get_trace_logger_handle(tracer(&mut providers, &mut memory), (HandleOut::narrow(Va::new(0)),)).unwrap();
        prop_assert_eq!(null, Answer::wide(Some(WinError::code::<0x57>()), u64::from(u32::MAX)));
    }
}
