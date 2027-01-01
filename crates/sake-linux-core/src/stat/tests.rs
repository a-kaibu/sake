use proptest::prelude::*;

use super::*;
use crate::signal::Signal;

fn life() -> impl Strategy<Value = Life> {
    let number = 0..=u64::from(u32::MAX);
    let memory = proptest::array::uniform8(number).prop_map(|[size, resident, code, data, stack, heap, arguments, environment]| Memory {
        size,
        resident,
        code: Span { start: code, end: code.saturating_add(1) },
        data: Span { start: data, end: data.saturating_add(1) },
        stack,
        heap,
        arguments: Span { start: arguments, end: arguments.saturating_add(1) },
        environment: Span { start: environment, end: environment.saturating_add(1) },
    });
    let activity = prop_oneof![Just(Activity::Running), Just(Activity::Sleeping), Just(Activity::Uninterruptible), Just(Activity::Stopped), Just(Activity::Traced)];
    prop_oneof![
        (activity, memory).prop_map(|(activity, memory)| Life::Alive(activity, memory)),
        any::<u8>().prop_map(|code| Life::Ended(Exit::Code(code))),
        (1..=64u32).prop_filter_map("番号", Signal::numbered).prop_map(|signal| Life::Ended(Exit::Signal(signal))),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_line_has_every_field(
        life in life(),
        name in proptest::collection::vec(1..=255u8, 0..16),
        ids in any::<[u32; 4]>(),
        executed in any::<bool>(),
        counts in any::<[u64; 6]>(),
        signals in any::<[u64; 4]>(),
        nice in -20_i8..=19,
        held in proptest::option::of(any::<[u32; 2]>()),
    ) {
        let [process, parent, group, session] = ids;
        let [faults, children_faults, ticks, children_ticks, started, threads] = counts;
        let [pending, blocked, ignored, caught] = signals;
        let terminal = held.map(|[device, foreground]| Terminal { device, foreground });
        let [device, foreground] = held.map_or(["0".to_owned(), "-1".to_owned()], |numbers| numbers.map(|number| number.to_string()));
        let status = Status { process, name: &name, life, parent, group, session, terminal, executed, faults: [faults, children_faults], ticks: [ticks, children_ticks], started, pending, blocked, ignored, caught, nice, threads };
        let line = line(&status);
        let mut head = format!("{process} (").into_bytes();
        head.extend_from_slice(&name);
        head.extend_from_slice(b") ");
        prop_assert!(line.starts_with(&head));
        prop_assert_eq!(line.last(), Some(&b'\n'));
        let rest = &line[head.len()..line.len().saturating_sub(1)];
        let rest: Vec<String> = std::str::from_utf8(rest).unwrap().split(' ').map(str::to_owned).collect();
        // (欄 3 から 52)
        prop_assert_eq!(rest.len(), 50);
        let field = |number: usize| rest[number.checked_sub(3).unwrap()].clone();
        let mask = |signals: u64| (signals % (1 << 31)).to_string();
        let (state, asleep, exit, flags, memory) = match life {
            Life::Alive(Activity::Running, memory) => ("R", "0", 0, 0, memory),
            Life::Alive(Activity::Sleeping, memory) => ("S", "1", 0, 0, memory),
            Life::Alive(Activity::Uninterruptible, memory) => ("D", "1", 0, 0, memory),
            Life::Alive(Activity::Stopped, memory) => ("T", "1", 0, 0, memory),
            Life::Alive(Activity::Traced, memory) => ("t", "1", 0, 0, memory),
            Life::Ended(Exit::Code(code)) => ("Z", "1", u32::from(code) << 8, 0x800c, Memory::default()),
            Life::Ended(Exit::Signal(signal)) => ("Z", "1", u32::from(signal.number()), 0x840c, Memory::default()),
        };
        let flags = flags | if executed { 0 } else { 0x40 };
        let expected = [
            (3, state.to_owned()), (4, parent.to_string()), (5, group.to_string()), (6, session.to_string()), (7, device), (8, foreground),
            (9, flags.to_string()), (10, faults.to_string()), (11, children_faults.to_string()), (14, ticks.to_string()), (16, children_ticks.to_string()),
            (18, 20_i32.saturating_add(nice.into()).to_string()), (19, nice.to_string()), (20, threads.to_string()), (22, started.to_string()), (23, memory.size.to_string()), (24, memory.resident.to_string()),
            (25, u64::MAX.to_string()), (26, memory.code.start.to_string()), (27, memory.code.end.to_string()), (28, memory.stack.to_string()),
            (31, mask(pending)), (32, mask(blocked)), (33, mask(ignored)), (34, mask(caught)), (35, asleep.to_owned()), (38, "17".to_owned()),
            (45, memory.data.start.to_string()), (46, memory.data.end.to_string()), (47, memory.heap.to_string()),
            (48, memory.arguments.start.to_string()), (49, memory.arguments.end.to_string()), (50, memory.environment.start.to_string()),
            (51, memory.environment.end.to_string()), (52, exit.to_string()),
        ];
        for (number, value) in expected {
            prop_assert_eq!(field(number), value, "欄 {}", number);
        }
    }
}
