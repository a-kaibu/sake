//! 実行ファイルの解析。

use super::{ElfError, Feature, Image, Malformed, Segment, StackMark, parse, protection};
use kome::Prot;
use proptest::prelude::*;
use sake::guest::{PAGE, Va};

const LIMIT: u32 = 0xFFFF_E000;
const CODE: u32 = 0x0804_8000;

/// プログラムヘッダ (種類、位置、番地、ファイルの長さ、メモリの長さ、旗) の表を持つ、長さ `len` の実行ファイル。
fn image(headers: &[[u32; 6]], len: usize) -> Vec<u8> {
    let mut exe = b"\x7fELF\x01\x01\x01".to_vec();
    exe.resize(16, 0);
    exe.extend([2u16, 3].iter().flat_map(|half| half.to_le_bytes()));
    exe.extend([1u32, CODE + 0x100, 52, 0, 0].iter().flat_map(|word| word.to_le_bytes()));
    exe.extend([52u16, 32, u16::try_from(headers.len()).unwrap(), 0, 0, 0].iter().flat_map(|half| half.to_le_bytes()));
    for [kind, offset, address, file, memory, flags] in headers {
        exe.extend([kind, offset, address, address, file, memory, flags, &PAGE].iter().flat_map(|word| word.to_le_bytes()));
    }
    let from = exe.len();
    exe.extend((from..len).map(|at| u8::try_from(at % 251).unwrap()));
    exe
}

#[test]
fn protections_follow_the_flags() {
    let read_execute = Prot::READ.with(kome::Access::Execute);
    let wanted = [Prot::NONE, read_execute, Prot::READ_WRITE, Prot::READ_WRITE_EXECUTE, Prot::READ, read_execute, Prot::READ_WRITE, Prot::READ_WRITE_EXECUTE];
    for (flags, wanted) in (0u32..).zip(wanted) {
        assert_eq!(protection(flags), wanted, "{flags}");
    }
}

#[test]
fn a_segment_shows_whole_file_pages() {
    let exe = image(&[[1, 0, CODE, 0x300, 0x300, 5], [0x6474_E551, 0, 0, 0, 0, 6]], 0x1800);
    let Image { entry, headers, header_count, segments, end, stack } = parse(&exe, LIMIT).unwrap();
    assert_eq!((entry, headers, header_count, end, stack), (Va::new(CODE + 0x100), Va::new(CODE + 52), 2, Va::new(CODE + 0x300), StackMark::Data));
    // ファイルの部分より後ろも、同じページに入るファイルの中身が見える。
    let [Segment { start, contents, zeroes, prot }] = &segments[..] else { panic!("{segments:?}") };
    assert_eq!((*start, *zeroes, *prot), (Va::new(CODE), 0, protection(5)));
    assert_eq!(contents[..], exe[..0x1000]);
}

#[test]
fn the_rest_of_the_last_page_is_zero_only_past_the_file_part() {
    let exe = image(&[[1, 0x234, CODE + 0x3234, 0x100, 0x2000, 6]], 0x1000);
    let parsed = parse(&exe, LIMIT).unwrap();
    let [Segment { start, contents, zeroes, .. }] = &parsed.segments[..] else { panic!("{parsed:?}") };
    assert_eq!((*start, *zeroes, contents.len()), (Va::new(CODE + 0x3000), 0x2000, 0x1000));
    assert_eq!(contents[..0x334], exe[..0x334]);
    assert!(contents[0x334..].iter().all(|byte| *byte == 0));
    // プログラムヘッダの表は、どの区画にも入っていない。
    assert_eq!((parsed.headers, parsed.stack), (Va::new(0), StackMark::Absent));
}

#[test]
fn other_files_are_refused_with_their_reason() {
    let load = [1, 0, CODE, 0x300, 0x300, 5];
    let exe = image(&[load], 0x1000);
    let changed = |at: usize, value: u8| {
        let mut exe = exe.clone();
        exe[at] = value;
        parse(&exe, LIMIT).unwrap_err()
    };
    assert_eq!(parse(b"MZ", LIMIT), Err(Malformed::Magic.into()));
    assert_eq!(changed(0, 0), Malformed::Magic.into());
    for at in [4, 5, 16, 18] {
        assert_eq!(changed(at, 9), Malformed::Machine.into());
    }
    assert_eq!(changed(16, 3), ElfError::Unsupported(Feature::PositionIndependent));
    assert_eq!(changed(42, 56), Malformed::ProgramHeaders.into());
    assert_eq!(changed(44, 0), Malformed::ProgramHeaders.into());
    assert_eq!(changed(45, 1), Malformed::ProgramHeaders.into());
    let with = |headers: &[[u32; 6]]| parse(&image(headers, 0x1000), LIMIT).unwrap_err();
    assert_eq!(with(&[load, [3, 0, 0, 1, 1, 4]]), ElfError::Unsupported(Feature::Interpreter));
    assert_eq!(with(&[[0x6474_E551, 0, 0, 0, 0, 7]]), Malformed::Segment.into());
    assert_eq!(with(&[[1, 0, CODE, 0x300, 0x200, 5]]), Malformed::Segment.into());
    assert_eq!(with(&[[1, 1, CODE, 0x300, 0x300, 5]]), Malformed::Segment.into());
    assert_eq!(with(&[[1, 0, LIMIT - 0x1000, 0x300, 0x1001, 5]]), Malformed::Segment.into());
    assert_eq!(with(&[[1, 0, CODE, 0x1001, 0x1001, 5]]), ElfError::Unsupported(Feature::PastEndOfFile));
    assert_eq!(with(&[load, [1, 0, CODE, 0, 0x10, 6]]), Malformed::Overlap.into());
}

proptest! {
    #[test]
    fn any_bytes_parse_without_panicking(headers in proptest::collection::vec(proptest::array::uniform6(prop_oneof![0u32..8, any::<u32>(), Just(CODE)]), 0..4), len in 0..0x3000usize, edits in proptest::collection::vec((0..200usize, any::<u8>()), 0..6)) {
        let mut exe = image(&headers, len);
        for (at, value) in edits {
            if let Some(byte) = exe.get_mut(at) { *byte = value; }
        }
        if let Ok(image) = parse(&exe, LIMIT) {
            let mut free = 0;
            for segment in &image.segments {
                let start = u64::from(segment.start.get());
                prop_assert!(start >= free && start.is_multiple_of(u64::from(PAGE)));
                free = start.saturating_add(u64::try_from(segment.contents.len()).unwrap()).saturating_add(u64::from(segment.zeroes));
                prop_assert!(free.is_multiple_of(u64::from(PAGE)) && free <= u64::from(LIMIT));
            }
        }
    }
}
