use proptest::prelude::*;

use crate::userns::Global;
use crate::userns::places::Reach;
use super::*;

const TRACER: Cause = Cause::Sent { process: 7, user: Global::new(1000) };

fn signal() -> impl Strategy<Value = Signal> {
    (1_u32..=64).prop_filter_map("番号", Signal::numbered)
}

fn event() -> impl Strategy<Value = Event> {
    prop_oneof![Just(Event::Fork), Just(Event::Vfork), Just(Event::Clone), Just(Event::Exec), Just(Event::VforkDone), Just(Event::Exit)]
}

fn stop() -> impl Strategy<Value = Stop> {
    prop_oneof![
        Just(Stop::Entry),
        Just(Stop::Exit),
        signal().prop_map(|signal| Stop::Signal(signal, Origin::Queued(Cause::Kernel))),
        signal().prop_map(Stop::Group),
        signal().prop_map(Stop::Event),
        (event(), any::<u32>()).prop_map(|(event, id)| Stop::Happened(event, id)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_the_same_identity_attaches(mine in (0_u32..3, 0_u32..3, any::<bool>()), theirs in (0_u32..3, 0_u32..3, any::<bool>()), peer in any::<bool>(), capable in any::<bool>()) {
        let tracer = Credentials { user: Global::new(mine.0), group: Global::new(mine.1), dumpable: mine.2 };
        let target = Credentials { user: Global::new(theirs.0), group: Global::new(theirs.1), dumpable: theirs.2 };
        let same = mine.0 == theirs.0 && mine.1 == theirs.1 && theirs.2;
        let reach = Reach { peer, capable };
        prop_assert_eq!(tracer.may_attach(target, reach), capable || (same && peer));
    }

    #[test]
    fn only_a_seized_tracee_listens(stop in stop(), seized: bool) {
        let options = Options { marks_calls: true, kills_on_exit: false, events: Events::NONE, suspends_seccomp: false };
        let mut tracee = if seized { Tracee::seize(3, options) } else { Tracee::new(3) };
        prop_assert_eq!((tracee.tracer(), tracee.seized(), tracee.stopped(), tracee.listening()), (3, seized, None, false));
        prop_assert_eq!(tracee.listen(), Err(Errno::Io));
        tracee.halt(stop);
        let before = tracee;
        let event = matches!(stop, Stop::Event(_));
        prop_assert_eq!(tracee.listen(), if seized && event { Ok(()) } else { Err(Errno::Io) });
        if seized && event {
            prop_assert_eq!((tracee.stopped(), tracee.answering(), tracee.unreported(), tracee.listening()), (Some(stop), None, None, true));
            tracee.wake();
            prop_assert_eq!((tracee.stopped(), tracee.listening()), (None, false));
        } else {
            prop_assert_eq!(tracee, before);
            prop_assert_eq!(tracee.answering(), Some(stop));
        }
    }

    #[test]
    fn a_stop_is_reported_once(stop in stop()) {
        let mut tracee = Tracee::new(3);
        prop_assert_eq!((tracee.tracer(), tracee.stopped(), tracee.unreported(), tracee.phase()), (3, None, None, Phase::Outside));
        tracee.halt(stop);
        prop_assert_eq!((tracee.stopped(), tracee.unreported()), (Some(stop), Some(stop)));
        tracee.reported();
        prop_assert_eq!((tracee.stopped(), tracee.unreported()), (Some(stop), None));
    }

    #[test]
    fn signals_go_on_only_from_a_stop(stop in stop(), data in prop_oneof![0_u64..=70, any::<u64>()]) {
        let mut tracee = Tracee::new(3);
        prop_assert_eq!(tracee.resume(Mode::Run, data, TRACER), Err(Errno::NoProcess));
        tracee.halt(stop);
        let before = tracee;
        match tracee.resume(Mode::Step, data, TRACER) {
            Err(errno) => {
                prop_assert_eq!((errno, data > 64), (Errno::Io, true));
                prop_assert_eq!(tracee, before);
            }
            Ok(onward) => {
                prop_assert_eq!((tracee.stopped(), tracee.unreported(), tracee.mode()), (None, None, Mode::Step));
                let wanted = u32::try_from(data).ok().and_then(Signal::numbered);
                let expected = match (wanted, stop) {
                    (None, _) | (Some(_), Stop::Group(_) | Stop::Event(_) | Stop::Happened(..)) => Onward::Nothing,
                    (Some(wanted), Stop::Entry | Stop::Exit) => Onward::Queue(wanted, Cause::Kernel),
                    (Some(wanted), Stop::Signal(stopped, origin)) => Onward::Deliver(wanted, if wanted == stopped { origin } else { Origin::Queued(TRACER) }),
                };
                prop_assert_eq!(onward, expected);
            }
        }
    }

    #[test]
    fn call_stops_are_marked(stop in stop(), marked: bool) {
        let number = stop.number(marked);
        let call = matches!(stop, Stop::Entry | Stop::Exit);
        prop_assert_eq!(number & 0x80 != 0, call && marked);
        prop_assert_eq!(stop.word(marked) & 0xFF, 0x7F);
        prop_assert_eq!(stop.filtered(), match stop {
            Stop::Happened(Event::Seccomp, data) => Some(data),
            Stop::Entry | Stop::Exit | Stop::Signal(..) | Stop::Group(_) | Stop::Event(_) | Stop::Happened(..) => None,
        });
        let event = match stop {
            Stop::Event(_) => 128,
            Stop::Happened(event, _) => event.number(),
            Stop::Entry | Stop::Exit | Stop::Signal(..) | Stop::Group(_) => 0,
        };
        prop_assert_eq!(stop.word(marked) >> 8, event << 8 | number);
        let code = if matches!(stop, Stop::Group(_) | Stop::Event(_)) { 5 } else { 4 };
        let status = if stop == Stop::Event(Signal::TRAP) { 0 } else { number % 0x80 };
        prop_assert_eq!(stop.child(marked), (code, status));
        prop_assert_eq!(stop.waited(marked), (4, event << 8 | number));
        let message = match stop {
            Stop::Entry => 1,
            Stop::Exit => 2,
            Stop::Signal(..) | Stop::Group(_) | Stop::Event(_) => 0,
            Stop::Happened(_, id) => u64::from(id),
        };
        prop_assert_eq!(stop.message(), message);
        if let Stop::Signal(_, origin) = stop {
            prop_assert_eq!(origin.cause(), Cause::Kernel);
        }
    }

    #[test]
    fn events_follow_the_options(bits: u64, seized: bool, thread: bool, vfork: bool, untraced: bool, asks: bool) {
        let events = Events::among(bits);
        for (event, bit) in [(Event::Fork, 2), (Event::Vfork, 4), (Event::Clone, 8), (Event::Exec, 0x10), (Event::VforkDone, 0x20), (Event::Exit, 0x40)] {
            prop_assert_eq!((events.wants(event), event.option()), (bits & bit != 0, bit));
        }
        let options = Options { marks_calls: false, kills_on_exit: true, events, suspends_seccomp: false };
        let following = options.follows(Birth { thread, vfork, untraced, asks });
        let event = match (vfork, thread) {
            (true, _) => Event::Vfork,
            (false, true) => Event::Clone,
            (false, false) => Event::Fork,
        };
        let report = (!untraced && events.wants(event)).then_some(event);
        prop_assert_eq!(following, Following { report, traced: report.is_some() || asks });
        let parent = if seized { Tracee::seize(3, options) } else { Tracee::new(3) };
        let child = parent.inherited();
        prop_assert_eq!((child.tracer(), child.seized(), child.options(), child.stopped()), (3, seized, parent.options(), None));
    }

    #[test]
    fn register_sets_are_bounded(kind in prop_oneof![Just(1_u64), Just(2), Just(0x200), Just(0x201), Just(0x202), Just(0x46E6_2B7F), 0_u64..0x300, any::<u64>()], length in prop_oneof![0_u64..600, any::<u64>()], general in 0_usize..240, layout in prop_oneof![Just(Layout::I386), Just(Layout::X64)]) {
        let fits = |size: usize| usize::try_from(length).map_or(size, |length| length.min(size));
        let expected = match (layout, kind) {
            (Layout::I386, 0x200 | 0x201) => Ok((Regset::Unmeasured, 0)),
            (Layout::X64, 0x201) => Err(Errno::NothingThere),
            (_, 0x202) => Err(if length % 8 == 0 { Errno::NoDevice } else { Errno::Invalid }),
            (Layout::I386, 1 | 2 | 0x46E6_2B7F) if length % 4 != 0 => Err(Errno::Invalid),
            (Layout::X64, 1 | 2) if length % 8 != 0 => Err(Errno::Invalid),
            (_, 1) => Ok((Regset::General, fits(general))),
            (Layout::I386, 2) => Ok((Regset::Float, fits(108))),
            (Layout::I386, 0x46E6_2B7F) | (Layout::X64, 2) => Ok((Regset::Extended, fits(512))),
            _ => Err(Errno::Invalid),
        };
        prop_assert_eq!(register_set(layout, Range { kind, length }, general), expected);
    }

    #[test]
    fn arm_register_sets_are_bounded(kind in prop_oneof![Just(1_u64), Just(2), 0x400_u64..0x410, 0_u64..0x300, any::<u64>()], length in prop_oneof![0_u64..600, any::<u64>()], general in 0_usize..280) {
        let fits = |size: usize| usize::try_from(length).map_or(size, |length| length.min(size));
        let bounded = |slot: u64, set: Regset, size: usize| if length.is_multiple_of(slot) { Ok((set, fits(size))) } else { Err(Errno::Invalid) };
        let expected = match kind {
            1 => bounded(8, Regset::General, general),
            2 => bounded(4, Regset::Float, 528),
            0x401 => bounded(8, Regset::ThreadLocal, 16),
            0x402 | 0x403 => Ok((Regset::Unmeasured, 0)),
            0x404 => bounded(4, Regset::CallNumber, 4),
            _ => Err(Errno::Invalid),
        };
        prop_assert_eq!(register_set(Layout::Arm64, Range { kind, length }, general), expected);
    }

    #[test]
    fn calls_are_described(instruction: u64, stack: u64, number: u64, arguments: [u64; 6], value in prop_oneof![-5000_i64..10, any::<i64>()]) {
        let place = Place { architecture: 3, instruction, stack };
        let none = described(place, Called::None);
        prop_assert_eq!(none.len(), 24);
        prop_assert_eq!(&none[..8], &[0, 0, 0, 0, 3, 0, 0, 0]);
        prop_assert_eq!(&none[8..16], instruction.to_le_bytes());
        prop_assert_eq!(&none[16..], stack.to_le_bytes());
        let entry = described(place, Called::Entry { number, arguments });
        prop_assert_eq!((entry[0], entry.len()), (1, 80));
        prop_assert_eq!(&entry[24..32], number.to_le_bytes());
        let (words, _) = entry[32..].as_chunks::<8>();
        prop_assert_eq!(words, arguments.map(u64::to_le_bytes));
        let exit = described(place, Called::Exit { value });
        prop_assert_eq!((exit[0], exit.len()), (2, 33));
        prop_assert_eq!(&exit[24..32], value.to_le_bytes());
        prop_assert_eq!(exit[32], u8::from((-4095..0).contains(&value)));
        let seccomp = described(place, Called::Seccomp { number, arguments, data: 7 });
        prop_assert_eq!((seccomp[0], seccomp.len()), (3, 84));
        prop_assert_eq!(&seccomp[24..80], &entry[24..]);
        prop_assert_eq!(&seccomp[80..], 7_u32.to_le_bytes());
    }

    #[test]
    fn unknown_options_are_refused(bits in prop_oneof![Just(0_u64), Just(1), Just(0x10_0000), 0_u64..=0x30_00FF, any::<u64>()]) {
        let known = bits & !0x30_00FF == 0;
        match Options::parsed(bits) {
            Err(errno) => prop_assert_eq!((errno, known), (Errno::Invalid, false)),
                        Ok(options) => prop_assert_eq!((u64::from(options.marks_calls) | u64::from(options.kills_on_exit) << 20 | u64::from(options.suspends_seccomp) << 21, options.events), (bits & 0x30_0001, Events::among(bits))),
        }
    }

    #[test]
    fn only_popf_and_iret_load_the_trap_flag(prefixes in proptest::collection::vec(prop_oneof![Just(0x66_u8), Just(0x67), Just(0xF3), Just(0x2E), Just(0x64), Just(0x40), Just(0x48), Just(0x4F)], 0..5), opcode in any::<u8>().prop_filter("接頭辞でない命令", |byte| !matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x40..=0x4F | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3)), rest: Vec<u8>, layout in prop_oneof![Just(Layout::I386), Just(Layout::X64), Just(Layout::Arm64)]) {
        let mut code = prefixes.clone();
        code.push(opcode);
        code.extend(rest);
        let loads = layout.loads_flags(&code);
        // (32 ビットの 0x40-0x4F は inc と dec の命令)
        let hidden = layout == Layout::I386 && prefixes.iter().any(|byte| (0x40..=0x4F).contains(byte));
        prop_assert_eq!(loads, layout != Layout::Arm64 && !hidden && (opcode == 0x9D || opcode == 0xCF));
        let cut = layout.loads_flags(&prefixes);
        prop_assert!(!cut);
    }

    #[test]
    fn written_siginfo_keeps_what_linux_keeps(mut image: [u8; 128], signo in prop_oneof![1_u32..=64, any::<u32>()], code in prop_oneof![-70_i32..=130, any::<i32>()]) {
        for (at, value) in [(0, signo), (8, code.cast_unsigned())] {
            for (slot, byte) in image.iter_mut().skip(at).zip(value.to_le_bytes()) {
                *slot = byte;
            }
        }
        // 64 ビットは先頭の 48 バイトがそのまま残り、後ろは 0。
        let wide = Rewritten::read(Layout::X64, image.split_at(Rewritten::length(Layout::X64)).0);
        prop_assert_eq!(wide.signo(), signo);
        for (at, (&out, given)) in wide.image().iter().zip(image).enumerate() {
            prop_assert_eq!(out, if at < 48 { given } else { 0 });
        }
        let limit = match signo { 4 => 11, 7 => 5, 8 => 15, 11 => 10, 31 => 2, _ => 6 };
        let known = code == 0x80 || code == -60 || (-7..=0).contains(&code) || (1..=limit).contains(&code);
        prop_assert_eq!(wide.checks_the_rest(Layout::X64), !known);
        // 32 ビットは番号と code の並びの欄だけが残り、読み直しても変わらない。
        let narrow = Rewritten::read(Layout::I386, &image);
        prop_assert!(!narrow.checks_the_rest(Layout::I386));
        let out = narrow.image();
        prop_assert_eq!(Rewritten::read(Layout::I386, &out), narrow);
        prop_assert!(out.iter().zip(image).all(|(&out, given)| out == given || out == 0));
        // (本物で測った、残る欄のバイト数)
        let specific = (1..0x80).contains(&code) && matches!(signo, 4 | 5 | 7 | 8 | 11 | 17 | 29 | 31) && code <= limit;
        let kept: &[(usize, usize)] = match (signo, code) {
            (5, 6) if specific => &[(12, 28)],
            (7, 4 | 5) if specific => &[(12, 18)],
            (11, 3) if specific => &[(12, 16), (20, 28)],
            (11, 4) if specific => &[(12, 16), (20, 24)],
            (4 | 5 | 7 | 8 | 11, _) if specific => &[(12, 16)],
            (17, _) if specific => &[(12, 32)],
            (31, _) if specific => &[(12, 24)],
            (_, -2) => &[(12, 24)],
            (_, -5 | 0) => &[(12, 20)],
            (_, ..0) => &[(12, 24)],
            _ => &[(12, 20)],
        };
        for (at, (&out, given)) in out.iter().zip(image).enumerate().skip(12) {
            prop_assert_eq!(out, if kept.iter().any(|&(from, to)| (from..to).contains(&at)) { given } else { 0 });
        }
    }

    #[test]
    fn written_siginfo_replaces_the_cause(stop in stop(), named in signal(), wanted in signal(), image: [u8; 48], faulted: bool) {
        let mut image = image;
        for (slot, byte) in image.iter_mut().zip(u32::from(named.number()).to_le_bytes()) {
            *slot = byte;
        }
        let info = Rewritten::read(Layout::X64, &image);
        let mut tracee = Tracee::new(3);
        prop_assert_eq!(tracee.rewrite(info), Err(Errno::NoProcess));
        let stop = match stop {
            Stop::Signal(signal, _) if faulted => Stop::Signal(signal, Origin::Instruction(Cause::Kernel)),
            kept @ (Stop::Entry | Stop::Exit | Stop::Signal(..) | Stop::Group(_) | Stop::Event(_) | Stop::Happened(..)) => kept,
        };
        tracee.halt(stop);
        prop_assert_eq!(tracee.written(), None);
        let group = matches!(stop, Stop::Group(_));
        prop_assert_eq!(tracee.rewrite(info), if group { Err(Errno::Invalid) } else { Ok(()) });
        prop_assert_eq!(tracee.written(), (!group).then_some(info));
        let onward = tracee.resume(Mode::Run, u64::from(wanted.number()), TRACER);
        prop_assert_eq!(tracee.written(), None);
        if let Stop::Signal(_, origin) = stop {
            let cause = Cause::Rewritten { info, instruction: matches!(origin, Origin::Instruction(_)) };
            let expected = if named == wanted { cause } else { TRACER };
            prop_assert_eq!(onward, Ok(Onward::Deliver(wanted, Origin::Queued(expected))));
        }
    }

    #[test]
    fn debug_registers_are_in_struct_user(offset in 0_u64..1100) {
        let within = |first: u64, word: u64| (0..8).find(|index| (first.saturating_add(word.saturating_mul(*index))..first.saturating_add(word.saturating_mul(index.saturating_add(1)))).contains(&offset));
        prop_assert_eq!(Layout::I386.debug_register(offset), within(252, 4));
        prop_assert_eq!(Layout::X64.debug_register(offset), within(848, 8));
        prop_assert_eq!(Layout::Arm64.debug_register(offset), None);
        prop_assert!(Layout::X64.breakpoint_limit() < Layout::I386.breakpoint_limit());
    }

    #[test]
    fn only_repeated_string_instructions_repeat(before in prop::collection::vec(prop_oneof![Just(0x66_u8), Just(0x2E), Just(0x67)], 0..3), rep in prop_oneof![Just(None), Just(Some(0xF2_u8)), Just(Some(0xF3))], opcode: u8) {
        let mut code = before;
        code.extend(rep);
        code.push(opcode);
        let string = [0x6C, 0x6D, 0x6E, 0x6F, 0xA4, 0xA5, 0xA6, 0xA7, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE, 0xAF].contains(&opcode);
        let prefix = [0x26, 0x2E, 0x36, 0x3E, 0x64, 0x65, 0x66, 0x67, 0xF0, 0xF2, 0xF3].contains(&opcode);
        for layout in [Layout::I386, Layout::X64] {
            prop_assert_eq!(layout.repeats(&code), rep.is_some() && string && !prefix);
        }
        prop_assert!(!Layout::Arm64.repeats(&code));
    }

}
