use proptest::prelude::*;

use super::*;

const NOW: u64 = 1_000_000_000_000;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_monotonic_and_boot_clocks_are_shifted(id in 0_u32..16) {
        prop_assert_eq!(clock_of(id).is_some(), [1, 4, 6, 7, 9].contains(&id));
    }

    #[test]
    fn a_shift_is_undone(offset in -1_000_000_i64..1_000_000, host in 2_000_000_u64..u64::MAX / 2) {
        let shift = Offsets { monotonic: offset, boottime: 0 }.of(Clock::Monotonic);
        prop_assert_eq!(shift.host(shift.seen(host)), host);
        prop_assert_eq!(shift.host(0), 0_u64.saturating_add_signed(offset.saturating_neg()));
    }

    #[test]
    fn offsets_are_listed_as_they_were_written(seconds in -999_i64..1_000_000, nanos in 0_u32..1_000_000_000, boot: bool) {
        let (name, clock) = if boot { ("7", Clock::Boottime) } else { ("monotonic", Clock::Monotonic) };
        let text = format!("{name} {seconds} {nanos}\n");
        let write = parse(text.as_bytes()).map_err(|errno| TestCaseError::fail(format!("{errno:?}")))?;
        prop_assert_eq!(write.consumed, text.len());
        prop_assert_eq!(write.lines.as_slice(), &[Written { clock, seconds, nanos: nanos.into() }]);
        let offsets = written(Offsets::default(), &write.lines, NOW).map_err(|errno| TestCaseError::fail(format!("{errno:?}")))?;
        let listed = String::from_utf8(offsets.listed()).map_err(|error| TestCaseError::fail(error.to_string()))?;
        let line = listed.lines().nth(usize::from(boot)).map_or("", |line| line);
        let fields: Vec<&str> = line.split_ascii_whitespace().collect();
        prop_assert_eq!(fields, vec![if boot { "boottime" } else { "monotonic" }.to_owned(), seconds.to_string(), nanos.to_string()]);
    }

    // (手元の Linux 6.18 が同じ書き込みに返した答え)
    #[test]
    fn only_two_lines_are_read((text, answer) in prop::sample::select(vec![
        ("monotonic 1 0\nboottime 2 0\nmonotonic 9 0\n", Some(27)),
        ("monotonic 3 0 0\n", Some(16)),
        ("monotonic5 6\n", Some(13)),
        ("  monotonic\t7\t8  \n", Some(18)),
        ("monotonic 1 5x\n", Some(15)),
        ("1 2 3", Some(5)),
        ("monotonic +4 0\n", None),
        ("monotonic 1.5 0\n", None),
        ("monotonic 1 0\n\n", None),
        ("monotonic 1 -0\n", None),
        ("monotonic 1 +5\n", None),
        ("monotonic 1 0\n\nboottime 1 0\n", None),
        ("monotonic 1 1000000000", None),
        ("realtime 1 0", None),
        ("", None),
        ("\n", None),
    ])) {
        prop_assert_eq!(parse(text.as_bytes()).ok().map(|write| write.consumed), answer);
    }

    #[test]
    fn a_time_before_the_start_is_refused(back in 2_000_i64..1_000_000) {
        let lines = [Written { clock: Clock::Monotonic, seconds: back.saturating_neg(), nanos: 0 }];
        prop_assert_eq!(written(Offsets::default(), &lines, NOW), Err(Errno::Range));
    }

    #[test]
    fn only_children_move_to_a_new_space(thread in 2_u32..100, shares: bool) {
        let child = thread.saturating_add(1);
        let mut spaces = Spaces::default();
        spaces.create(thread, Place::INITIAL);
        let made = spaces.number_for_children(thread);
        prop_assert!(made.is_some() && spaces.number(thread).is_none());
        if shares {
            spaces.share(Fork { parent: thread, child });
            prop_assert_eq!((spaces.number(child), spaces.number_for_children(child)), (None, made));
            spaces.execute(child);
        } else {
            spaces.fork(Fork { parent: thread, child });
        }
        prop_assert_eq!(spaces.number(child), made);
        spaces.renumber(Renumbering { from: child, to: 1 });
        prop_assert_eq!(spaces.number(1), made);
        spaces.join(1, None);
        prop_assert_eq!(spaces.number_for_children(1), None);
        spaces.forget(thread);
        prop_assert_eq!(spaces.number_for_children(thread), None);
    }

    #[test]
    fn offsets_are_set_before_anyone_enters(offset in 1_i64..1_000_000, enters: bool) {
        let mut spaces = Spaces::default();
        let offsets = Offsets { monotonic: offset, boottime: offset };
        prop_assert_eq!(spaces.set(2, offsets), Err(Errno::Access));
        spaces.create(2, Place::INITIAL);
        prop_assert_eq!(spaces.owner_for_children(2), Place::INITIAL);
        prop_assert_eq!(spaces.number_for_children(2).and_then(|number| spaces.owner_numbered(number)), Some(Place::INITIAL));
        if enters {
            spaces.fork(Fork { parent: 2, child: 3 });
            prop_assert_eq!(spaces.set(2, offsets), Err(Errno::Access));
        } else {
            prop_assert_eq!(spaces.set(2, offsets), Ok(()));
            spaces.execute(2);
            prop_assert_eq!(spaces.offsets(2), offsets);
            prop_assert_eq!(spaces.offsets_for_children(2), offsets);
        }
    }
}
