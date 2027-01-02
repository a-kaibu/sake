use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::portable::{Portable as _, ProcessInformationOut, ShellExecuteAt};
use sake_winapi::word::Word;

use super::shell::Outcome;
use super::{Answer, Given, Handover, exe_names, handover_of, startup_size, with_extension};

/// 測った形の STARTUPINFO を組み立てる。
fn built(width: Word, flags: u32, streams: [u64; 3]) -> Vec<u8> {
    let size = startup_size(width);
    let mut bytes = vec![0u8; size];
    let (flags_at, at) = match width {
        Word::Narrow => (44, [56, 60, 64]),
        Word::Wide => (60, [80, 88, 96]),
    };
    bytes[0..4].copy_from_slice(&u32::try_from(size).unwrap().to_le_bytes());
    bytes[flags_at..].split_at_mut(4).0.copy_from_slice(&flags.to_le_bytes());
    for (offset, value) in at.into_iter().zip(streams) {
        let step = match width {
            Word::Narrow => 4,
            Word::Wide => 8,
        };
        bytes[offset..].split_at_mut(step).0.copy_from_slice(&value.to_le_bytes()[..step]);
    }
    bytes
}

fn widths() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_startup_information_is_read_by_width(width in widths(), streams in any::<[u32; 3]>(), inherit: bool, dirty in 4usize..68) {
        let wide = streams.map(u64::from);
        let none = handover_of(&built(width, 0, [0; 3]), width, inherit);
        prop_assert_eq!(none, Some(Handover { inherit, streams: None }));
        let with = handover_of(&built(width, 0x100, wide), width, inherit);
        prop_assert_eq!(with, inherit.then_some(Handover { inherit, streams: Some(streams) }));
        let mut other = built(width, 0, [0; 3]);
        other[0] ^= 1;
        prop_assert_eq!(handover_of(&other, width, inherit), None);
        let short = built(width, 0, [0; 3]);
        prop_assert_eq!(handover_of(short.split_last().map_or(&[][..], |(_, rest)| rest), width, inherit), None);
        // lpReserved から dwFillAttribute までの欄はどれも 0 でなければ扱わない。
        let at = if width == Word::Wide { dirty.clamp(8, 59) } else { dirty.min(43) };
        let mut reserved = built(width, 0, [0; 3]);
        reserved[at] = 1;
        prop_assert_eq!(handover_of(&reserved, width, inherit), None);
    }

    #[test]
    fn prop_handles_are_the_low_half(high in any::<u32>()) {
        let value = (u64::from(high) << 32) | 0xFFFF_FFFF;
        let read = handover_of(&built(Word::Wide, 0x100, [value, 0, 0]), Word::Wide, true);
        prop_assert_eq!(read.is_some(), high == 0 || high == u32::MAX);
    }

    #[test]
    fn prop_the_longest_name_is_tried_last(line in "[a-b \"\t]{0,8}") {
        let line = line.as_bytes();
        for (start, end) in exe_names(line) {
            prop_assert!(start < end && end <= line.len());
        }
        let extended = with_extension(line);
        prop_assert!(extended.starts_with(line));
    }

    /// 止めるときに載る名前は、A と W の対ごとに終わりの一文字だけが違う。
    #[test]
    fn the_two_widths_are_named_by_their_last_letter(at in any::<u32>(), process: bool, pending: bool) {
        let given = Given { process, pending };
        let (process, shell) = (ProcessInformationOut::narrow(Va::new(at)), ShellExecuteAt::narrow(Va::new(at)));
        for (narrow, wide) in [(Answer::Process(process), Answer::WideProcess(process)), (Answer::Shell(shell, given), Answer::ShellWide(shell, given)), (Answer::Instance, Answer::InstanceWide)] {
            let stem = narrow.api().strip_suffix('A');
            prop_assert!(stem.is_some());
            prop_assert_eq!(stem, wide.api().strip_suffix('W'));
        }
    }
}

proptest! {
    #[test]
    fn the_outcome_is_written_in_the_width_of_the_structure(wide in any::<bool>(), handle in any::<u32>(), denied in any::<bool>()) {
        let (info, instance, process, size) = if wide { (ShellExecuteAt::from_slot(0x1000, Word::Wide).unwrap(), 56, 104, 112) } else { (ShellExecuteAt::narrow(Va::new(0x1000)), 32, 56, 60) };
        let outcome = if denied { Outcome::Denied } else { Outcome::Started(handle) };
        let mut heap = SoleHeap::new();
        let mut expected = vec![0xCC_u8; size];
        heap.guest().write(info.at(), &expected)?;
        outcome.write(&mut heap.guest(), info)?;
        let mut put = |at: usize, value: u32| {
            let bytes = u64::from(value).to_le_bytes();
            let field = &bytes[..if wide { 8 } else { 4 }];
            expected[at..][..field.len()].copy_from_slice(field);
        };
        put(instance, outcome.instance());
        if !denied {
            put(process, handle);
        }
        prop_assert_eq!(heap.guest().read_vec(info.at(), size)?, expected);
    }
}
