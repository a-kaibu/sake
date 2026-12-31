use std::collections::VecDeque;
use std::convert::Infallible;

use proptest::prelude::*;

use super::*;
use crate::errno::Errno;

/// 列の中の位置。
fn index(at: impl TryInto<usize>) -> usize {
    at.try_into().ok().unwrap()
}

/// `at` から `len` 個。
fn span(at: usize, len: usize) -> std::ops::Range<usize> {
    at..at.checked_add(len).unwrap()
}

/// ゲストと OS が分け合うメモリの手本。
#[derive(Debug, PartialEq, Eq)]
struct Memory {
    rings: Vec<u8>,
    entries: Vec<u8>,
}

impl Memory {
    fn new(layout: Layout) -> Memory {
        Memory { rings: vec![0; index(layout.pages(Part::Rings))], entries: vec![0; index(layout.pages(Part::Entries))] }
    }

    fn word(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.rings[span(at, 4)].try_into().unwrap())
    }

    fn set(&mut self, at: usize, value: u32) {
        self.rings[span(at, 4)].copy_from_slice(&value.to_le_bytes());
    }

    fn part(&mut self, part: Part) -> &mut Vec<u8> {
        match part {
            Part::Rings => &mut self.rings,
            Part::Entries => &mut self.entries,
        }
    }
}

impl Shared for Memory {
    type Failure = Infallible;

    fn read(&mut self, part: Part, at: u64, out: &mut [u8]) -> Result<(), Infallible> {
        let range = span(index(at), out.len());
        out.copy_from_slice(&self.part(part)[range]);
        Ok(())
    }

    fn write(&mut self, part: Part, at: u64, data: &[u8]) -> Result<(), Infallible> {
        let range = span(index(at), data.len());
        self.part(part)[range].copy_from_slice(data);
        Ok(())
    }
}

/// 完了の輪の `head` 番目の答えの位置。
fn completed_at(layout: Layout, head: u32) -> usize {
    index((head & layout.completions().wrapping_sub(1)).saturating_mul(layout.completion_size()).saturating_add(64))
}

fn request(entries: u32) -> Asked {
    Asked { entries, completions: 0, flags: 0, queue: 0, clean: true }
}

proptest! {
    #[test]
    fn rings_are_powers_of_two_within_the_limits(entries in 0_u32..70_000, completions in 0_u32..200_000, sized in any::<bool>(), clamp in any::<bool>(), wide in any::<bool>(), no_array in any::<bool>()) {
        let mut given = 0;
        for (on, flag) in [(sized, flags::CQ_SIZE), (clamp, flags::CLAMP), (wide, flags::CQE32 | flags::SQE128), (no_array, flags::NO_SQARRAY)] {
            if on {
                given |= flag;
            }
        }
        let asked = Asked { completions, flags: given, ..request(entries) };
        match negotiate(asked) {
            Ok(setup) => {
                let layout = setup.layout;
                prop_assert!(layout.requests().is_power_of_two() && layout.completions().is_power_of_two());
                prop_assert!(layout.requests() <= 32_768 && layout.completions() <= 65_536);
                prop_assert!(layout.completions() >= layout.requests());
                prop_assert!(layout.requests() >= entries.min(32_768));
                // Linux は 32 バイトの答えのとき、先頭 (64) と 16 バイトの答えの並びの和を二倍にする。
                let answers = u64::from(layout.completions()).saturating_mul(16).saturating_add(64).saturating_mul(if wide { 2 } else { 1 });
                prop_assert_eq!(layout.array().map(u64::from), (!no_array).then(|| answers.next_multiple_of(64)));
                for part in [Part::Rings, Part::Entries] {
                    prop_assert!(layout.pages(part) >= layout.bytes(part) && layout.pages(part).is_multiple_of(4096));
                }
            }
            Err(rejected) => {
                prop_assert_eq!(rejected, Rejected::Errno(Errno::Invalid));
                let too_many = entries == 0 || (entries > 32_768 && !clamp);
                let cq_bad = sized && (completions == 0 || (completions > 65_536 && !clamp) || completions.min(65_536).next_power_of_two() < entries.min(32_768).next_power_of_two());
                prop_assert!(too_many || cq_bad);
            }
        }
    }

    #[test]
    fn flags_are_refused_or_unheld(bit in 0_u32..32, entries in 1_u32..10) {
        let flag = 1_u32 << bit;
        let decided = negotiate(Asked { flags: flag, completions: 16, ..request(entries) });
        let held = [3, 4, 5, 7, 8, 10, 11, 12, 16];
        let unheld = [0, 1, 6, 14];
        match decided {
            Ok(_) => prop_assert!(held.contains(&bit)),
            Err(Rejected::Unheld) => prop_assert!(unheld.contains(&bit)),
            Err(Rejected::Errno(errno)) => prop_assert!(!held.contains(&bit) && !unheld.contains(&bit) && errno == Errno::Invalid),
        }
        let pairs = [(flags::DEFER_TASKRUN | flags::SINGLE_ISSUER, true), (flags::TASKRUN_FLAG | flags::COOP_TASKRUN, true), (flags::DEFER_TASKRUN, false), (flags::TASKRUN_FLAG, false)];
        for (given, accepted) in pairs {
            let made = negotiate(Asked { flags: given, ..request(entries) }).is_ok();
            prop_assert_eq!(made, accepted);
        }
        let dirty = negotiate(Asked { clean: false, ..request(entries) }).is_err();
        prop_assert!(dirty);
    }

    #[test]
    fn parameters_are_read_and_written_back(entries in 1_u32..100, bytes in proptest::collection::vec(any::<u8>(), 120)) {
        let mut given: [u8; PARAMETERS] = bytes.clone().try_into().unwrap();
        let read = asked(entries, &given).unwrap();
        let word = |at: usize| u32::from_le_bytes(bytes[span(at, 4)].try_into().unwrap());
        prop_assert_eq!((read.completions, read.flags, read.queue), (word(4), word(8), word(24)));
        prop_assert_eq!(read.clean, bytes[28..40].iter().all(|byte| *byte == 0));
        prop_assert_eq!(asked(entries, &given[..119]), None);
        let setup = negotiate(request(entries)).unwrap();
        setup.write_into(&mut given);
        let written = |at: usize| u32::from_le_bytes(given[span(at, 4)].try_into().unwrap());
        prop_assert_eq!([written(0), written(4)], [setup.layout.requests(), setup.layout.completions()]);
        prop_assert_eq!(written(20), FEATURES);
        prop_assert_eq!(written(64), setup.layout.array().unwrap());
        prop_assert_eq!([written(8), written(12), written(16), written(24)], [word(8), word(12), word(16), word(24)]);
    }

    #[test]
    fn only_the_documented_offsets_map(offset in any::<u64>(), pick in 0_usize..3) {
        let known = [0, 0x800_0000, 0x1000_0000];
        prop_assert_eq!(region(known[pick]).map(Region::part), Some([Part::Rings, Part::Rings, Part::Entries][pick]));
        prop_assert_eq!(region(offset).is_some(), known.contains(&offset));
        prop_assert!(Part::Rings.index() != Part::Entries.index());
    }

    #[test]
    fn completions_are_laid_out_as_linux_does(user_data in any::<u64>(), result in any::<i32>(), flags in any::<u32>()) {
        let bytes = Completion { user_data, result, flags }.bytes();
        prop_assert_eq!(&bytes[..8], &user_data.to_le_bytes());
        prop_assert_eq!(&bytes[8..12], &result.to_le_bytes());
        prop_assert_eq!(&bytes[12..], &flags.to_le_bytes());
    }

    #[test]
    fn entries_are_read_from_their_fields(bytes in proptest::collection::vec(any::<u8>(), 64)) {
        let bytes: [u8; 64] = bytes.try_into().unwrap();
        let entry = Entry::read(&bytes);
        prop_assert_eq!((entry.opcode, entry.flags), (bytes[0], bytes[1]));
        prop_assert_eq!(entry.priority.to_le_bytes(), [bytes[2], bytes[3]]);
        prop_assert_eq!(&entry.descriptor.to_le_bytes(), &bytes[4..8]);
        prop_assert_eq!(&entry.offset.to_le_bytes(), &bytes[8..16]);
        prop_assert_eq!(&entry.address.to_le_bytes(), &bytes[16..24]);
        prop_assert_eq!(&entry.length.to_le_bytes(), &bytes[24..28]);
        prop_assert_eq!(&entry.operation_flags.to_le_bytes(), &bytes[28..32]);
        prop_assert_eq!(&entry.user_data.to_le_bytes(), &bytes[32..40]);
        prop_assert_eq!(&entry.personality.to_le_bytes(), &bytes[42..44]);
    }

    #[test]
    fn entries_are_judged_as_linux_does(opcode in any::<u8>(), flags in any::<u8>(), priority in 0_u16..2, personality in 0_u16..2, user_data in any::<u64>()) {
        let entry = Entry { opcode, flags, priority, descriptor: -1, offset: 0, address: 0, length: 0, operation_flags: 0, user_data, personality };
        let refused = |number: i32| Verdict::Refused(Completion { user_data, result: number.wrapping_neg(), flags: 0 });
        let expected = if opcode >= 55 || flags & 0x80 != 0 {
            refused(22)
        } else if opcode != 0 {
            Verdict::Unheld(opcode)
        } else if flags & 0x20 != 0 {
            refused(95)
        } else if flags & 0x0E != 0 {
            Verdict::Unheld(0)
        } else if priority != 0 || personality != 0 {
            refused(22)
        } else {
            Verdict::Done { completion: Completion { user_data, result: 0, flags: 0 }, quiet: flags & 0x40 != 0 }
        };
        prop_assert_eq!(judge(&entry), expected);
        prop_assert_eq!(supported(opcode), opcode == 0);
    }

    #[test]
    fn the_probe_lists_what_can_be_done(wanted in 0_u32..300) {
        let bytes = probe(wanted);
        let listed = index(wanted.min(55));
        prop_assert_eq!(bytes.len(), listed.saturating_mul(8).saturating_add(16));
        prop_assert_eq!((bytes[0], usize::from(bytes[1])), (54, listed));
        for (opcode, entry) in bytes[16..].chunks(8).enumerate() {
            prop_assert_eq!(usize::from(entry[0]), opcode);
            prop_assert_eq!(entry[2], u8::from(opcode == 0));
        }
    }

    #[test]
    fn the_ring_keeps_its_protocol(
        entries in 1_u32..6,
        steps in proptest::collection::vec((0_u32..3, 0_u32..5), 1..40),
        wide in any::<bool>(),
        no_array in any::<bool>(),
    ) {
        let mut given = 0;
        for (on, flag) in [(wide, flags::CQE32), (no_array, flags::NO_SQARRAY)] {
            if on {
                given |= flag;
            }
        }
        let layout = negotiate(Asked { flags: given, ..request(entries) }).unwrap().layout;
        let mut memory = Memory::new(layout);
        let mut ring = Ring::new(layout);
        ring.prepare(&mut memory).unwrap();
        prop_assert_eq!([memory.word(16), memory.word(24)], [layout.requests().wrapping_sub(1), layout.requests()]);
        prop_assert_eq!([memory.word(20), memory.word(28)], [layout.completions().wrapping_sub(1), layout.completions()]);
        // (ゲストの側の手本: 出した要求と、答えの読み出し)
        let (mut submitted, mut expected) = (0_u64, VecDeque::new());
        let mut posted = 0_u64;
        let mut seen = 0_u64;
        for (kind, count) in steps {
            match kind {
                // ゲストが要求を書き、OS が取り出して答える。番号の列は時々輪の外を指す。
                0 => {
                    let tail = memory.word(4);
                    let room = layout.requests().wrapping_sub(tail.wrapping_sub(memory.word(0)));
                    for offset in 0..count.min(room) {
                        let slot = tail.wrapping_add(offset) & layout.requests().wrapping_sub(1);
                        let outside = submitted.checked_rem(5) == Some(4) && !no_array;
                        if let Some(array) = layout.array() {
                            memory.set(index(array.saturating_add(slot.saturating_mul(4))), if outside { layout.requests() } else { slot });
                        }
                        let at = slot.saturating_mul(layout.entry_size()).saturating_add(32);
                        memory.entries[span(index(at), 8)].copy_from_slice(&submitted.to_le_bytes());
                        expected.push_back((submitted, outside));
                        submitted = submitted.wrapping_add(1);
                    }
                    memory.set(4, tail.wrapping_add(count.min(room)));
                    let dropped = memory.word(32);
                    let mut lost = 0_u32;
                    while ring.waiting(&mut memory).unwrap() > 0 {
                        let (user_data, outside) = expected.pop_front().unwrap();
                        match ring.take(&mut memory).unwrap() {
                            Taken::Entry(entry) => {
                                prop_assert!(!outside);
                                prop_assert_eq!(entry.user_data, user_data);
                                ring.post(&mut memory, Completion { user_data: posted, result: 0, flags: 0 }).unwrap();
                                posted = posted.wrapping_add(1);
                            }
                            Taken::Dropped => {
                                prop_assert!(outside);
                                lost = lost.wrapping_add(1);
                            }
                        }
                    }
                    prop_assert_eq!(memory.word(32), dropped.wrapping_add(lost));
                }
                // ゲストが答えを読む。
                1 => {
                    for _ in 0..count {
                        let head = memory.word(8);
                        if head == memory.word(12) {
                            break;
                        }
                        prop_assert_eq!(&memory.rings[span(completed_at(layout, head), 8)], &seen.to_le_bytes());
                        seen = seen.wrapping_add(1);
                        memory.set(8, head.wrapping_add(1));
                    }
                }
                // OS が溢れた答えを出し直す。
                _ => ring.flush(&mut memory).unwrap(),
            }
            let ready = ring.ready(&mut memory).unwrap();
            prop_assert!(ready <= layout.completions());
            let held = posted.wrapping_sub(seen).wrapping_sub(u64::from(ready));
            if held > 0 {
                prop_assert_eq!(memory.word(36) & 2, 2);
            }
        }
        while seen < posted {
            ring.flush(&mut memory).unwrap();
            let head = memory.word(8);
            prop_assert!(head != memory.word(12));
            prop_assert_eq!(&memory.rings[span(completed_at(layout, head), 8)], &seen.to_le_bytes());
            seen = seen.wrapping_add(1);
            memory.set(8, head.wrapping_add(1));
        }
        ring.flush(&mut memory).unwrap();
        prop_assert_eq!(memory.word(36) & 2, 0);
    }
}
