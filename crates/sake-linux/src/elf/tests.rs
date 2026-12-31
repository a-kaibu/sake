//! 実行ファイルの解析。

use super::segment::protection;
use super::{Addressing, ElfError, Feature, Image, Malformed, Segment, StackMark, machine, parse};
use kome::Prot;
use proptest::prelude::*;
use crate::abi::Abi;
use kome::AddrWidth;
use sake_process::space::PAGE_BYTES;

const PAGE: u64 = PAGE_BYTES;
const CODE: u64 = 0x0804_8000;
const ABIS: [Abi; 3] = [Abi::I386, Abi::Arm64, Abi::X64];

/// プログラムヘッダ (種類、位置、番地、ファイルの長さ、メモリの長さ、旗) の表を持つ、長さ `len` の `abi` の実行ファイル。
fn image(abi: Abi, headers: &[[u64; 6]], len: usize) -> Vec<u8> {
    let (class, machine, header, each) = match abi {
        Abi::I386 => (1u8, 3u16, 52u16, 32u16),
        Abi::Arm64 => (2, 183, 64, 56),
        Abi::X64 => (2, 62, 64, 56),
    };
    let wide = |value: u64| match abi.width() {
        AddrWidth::Bits32 => value.to_le_bytes()[..4].to_vec(),
        AddrWidth::Bits64 => value.to_le_bytes().to_vec(),
    };
    let word = |value: u64| value.to_le_bytes()[..4].to_vec();
    let mut exe = vec![0x7F, b'E', b'L', b'F', class, 1, 1];
    exe.resize(16, 0);
    exe.extend([2u16, machine].iter().flat_map(|half| half.to_le_bytes()));
    exe.extend([word(1), wide(CODE + 0x100), wide(u64::from(header)), wide(0), word(0)].concat());
    exe.extend([header, each, u16::try_from(headers.len()).unwrap(), 0, 0, 0].iter().flat_map(|half| half.to_le_bytes()));
    assert_eq!(exe.len(), usize::from(header));
    for &[kind, offset, address, file, memory, flags] in headers {
        exe.extend(match abi.width() {
            AddrWidth::Bits32 => [word(kind), word(offset), word(address), word(address), word(file), word(memory), word(flags), word(PAGE)].concat(),
            AddrWidth::Bits64 => [word(kind), word(flags), wide(offset), wide(address), wide(address), wide(file), wide(memory), wide(PAGE)].concat(),
        });
    }
    let from = exe.len();
    exe.extend((from..len).map(|at| u8::try_from(at % 251).unwrap()));
    exe
}

#[test]
fn the_machine_is_read_from_the_header() {
    for abi in ABIS {
        let exe = image(abi, &[], 0x200);
        assert_eq!(machine(&exe), Some(abi));
        // 印・クラス・並び・CPU のどれかが違えば、どちらでもない。
        for at in [0, 3, 4, 5, 18, 19] {
            let mut other = exe.clone();
            other[at] ^= 0x40;
            assert_eq!(machine(&other), None, "{abi:?} {at}");
        }
        assert_eq!(machine(&exe[..19]), None);
    }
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
    for (abi, header) in ABIS.into_iter().zip([52, 64]) {
        let exe = image(abi, &[[1, 0, CODE, 0x300, 0x300, 5], [0x6474_E551, 0, 0, 0, 0, 6]], 0x1800);
        let Image { addressing, align, interpreter, entry, headers, header_count, segments, end, stack, code, data } = parse(&exe, abi).unwrap();
        assert_eq!((addressing, align, interpreter), (Addressing::Fixed, PAGE, None));
        assert_eq!((code, data), (sake_linux_core::stat::Span { start: CODE, end: CODE + 0x300 }, sake_linux_core::stat::Span { start: CODE, end: CODE + 0x300 }));
        assert_eq!((entry, headers, header_count, end, stack), (CODE + 0x100, CODE + header, 2, CODE + 0x300, StackMark::Data));
        // ファイルの部分より後ろも、同じページに入るファイルの中身が見える。
        let [Segment { start, contents, zeroes, prot, offset }] = &segments[..] else { panic!("{segments:?}") };
        assert_eq!((*start, *zeroes, *prot, *offset), (CODE, 0, protection(5), 0));
        assert_eq!(contents[..], exe[..0x1000]);
    }
}

#[test]
fn the_rest_of_the_last_page_is_zero_only_past_the_file_part() {
    for abi in ABIS {
        let exe = image(abi, &[[1, 0x234, CODE + 0x3234, 0x100, 0x2000, 6]], 0x1000);
        let parsed = parse(&exe, abi).unwrap();
        let [Segment { start, contents, zeroes, .. }] = &parsed.segments[..] else { panic!("{parsed:?}") };
        assert_eq!((*start, *zeroes, contents.len()), (CODE + 0x3000, 0x2000, 0x1000));
        assert_eq!(contents[..0x334], exe[..0x334]);
        assert!(contents[0x334..].iter().all(|byte| *byte == 0));
        // プログラムヘッダの表は、どの区画にも入っていない。
        assert_eq!((parsed.headers, parsed.stack), (0, StackMark::Absent));
    }
}

#[test]
fn segments_above_4_gib_keep_their_address() {
    let high = 0xFFF0_0000_0000;
    let exe = image(Abi::Arm64, &[[1, 0, high, 0x300, 0x2_0000_0000, 6]], 0x1000);
    let parsed = parse(&exe, Abi::Arm64).unwrap();
    assert_eq!((parsed.segments[0].start, parsed.segments[0].zeroes, parsed.end), (high, 0x1_FFFF_F000, high + 0x2_0000_0000));
}

#[test]
fn other_files_are_refused_with_their_reason() {
    // 種類ごとの、プログラムヘッダの一つの長さの欄の場所と、他の種類の長さ。
    for (abi, size, other) in [(Abi::I386, 42, 56), (Abi::Arm64, 54, 32)] {
        let load = [1, 0, CODE, 0x300, 0x300, 5];
        let exe = image(abi, &[load], 0x1000);
        let changed = |at: usize, value: u8| {
            let mut exe = exe.clone();
            exe[at] = value;
            parse(&exe, abi).unwrap_err()
        };
        assert_eq!(parse(b"MZ", abi), Err(Malformed::Magic.into()));
        assert_eq!(parse(&exe[..40], abi), Err(Malformed::Magic.into()));
        assert_eq!(changed(0, 0), Malformed::Magic.into());
        for at in [16, 18] {
            assert_eq!(changed(at, 9), Malformed::Machine.into());
        }
        // カーネルは、クラスと並びの欄を見ない。
        for at in [4, 5] {
            let mut other = exe.clone();
            other[at] = 9;
            assert!(parse(&other, abi).is_ok(), "{abi:?} {at}");
        }
        assert_eq!(parse(&{ let mut wide = exe.clone(); wide[18] = 62; wide }, Abi::I386), Err(ElfError::Unsupported(Feature::X64)));
        for wrong in ABIS.into_iter().filter(|wrong| *wrong != abi) {
            assert_eq!(parse(&exe, wrong), Err(Malformed::Machine.into()));
        }
        let mut relative = exe.clone();
        relative[16] = 3;
        assert_eq!(parse(&relative, abi).map(|image| image.addressing), Ok(Addressing::Relative));
        assert_eq!(changed(size, other), Malformed::ProgramHeaders.into());
        assert_eq!(changed(size + 2, 0), Malformed::ProgramHeaders.into());
        assert_eq!(changed(size + 3, 1), Malformed::ProgramHeaders.into());
        let with = |headers: &[[u64; 6]]| parse(&image(abi, headers, 0x1000), abi).unwrap_err();
        assert_eq!(with(&[load, [3, 0, 0, 1, 1, 4]]), Malformed::Interpreter.into());
        assert_eq!(with(&[[0x6474_E551, 0, 0, 0, 0, 7]]), Malformed::Segment.into());
        assert_eq!(with(&[[1, 0, CODE, 0x300, 0x200, 5]]), Malformed::Segment.into());
        assert_eq!(with(&[[1, 1, CODE, 0x300, 0x300, 5]]), Malformed::Segment.into());
        assert_eq!(with(&[[1, 0, abi.task_end() - 0x1000, 0x300, 0x1001, 5]]), Malformed::Segment.into());
        assert_eq!(with(&[[1, 0, CODE, 0x1001, 0x1001, 5]]), ElfError::Unsupported(Feature::PastEndOfFile));
        assert_eq!(with(&[load, [1, 0, CODE, 0, 0x10, 6]]), Malformed::Overlap.into());
    }
}

/// 名前 `text` を PT_INTERP の指す所 (ファイルの 0x800 から) に置いた実行ファイル。
fn interpreted(abi: Abi, text: &[u8], len: u64) -> Vec<u8> {
    let mut exe = image(abi, &[[1, 0, CODE, 0x900, 0x900, 5], [3, 0x800, 0, len, len, 4]], 0x1000);
    exe.iter_mut().skip(0x800).zip(text).for_each(|(byte, value)| *byte = *value);
    exe
}

#[test]
fn the_interpreter_is_named() {
    for abi in ABIS {
        let named = |text: &[u8], len: u64| parse(&interpreted(abi, text, len), abi).map(|image| image.interpreter);
        assert_eq!(named(b"/lib/ld.so\0", 11), Ok(Some(b"/lib/ld.so".to_vec())));
        // 途中の 0 で名前は終わる。
        assert_eq!(named(b"ld\0x\0", 5), Ok(Some(b"ld".to_vec())));
        for (text, len) in [(&b"ld"[..], 2), (b"\0", 1), (b"ld\0", 4097), (b"ld\0", 0x900)] {
            assert_eq!(named(text, len), Err(Malformed::Interpreter.into()), "{len}");
        }
    }
}

#[test]
fn a_moved_image_keeps_its_shape() {
    for abi in ABIS {
        let exe = image(abi, &[[1, 0, CODE, 0x300, 0x2000, 5]], 0x1000);
        let parsed = parse(&exe, abi).unwrap();
        assert_eq!(parsed.extent(), sake_linux_core::stat::Span { start: CODE, end: CODE + 0x2000 });
        let moved = parsed.clone().moved(0x1000, abi).unwrap();
        assert_eq!(moved.extent(), sake_linux_core::stat::Span { start: CODE + 0x1000, end: CODE + 0x3000 });
        assert_eq!((moved.entry, moved.headers, moved.end, moved.code.start), (parsed.entry + 0x1000, parsed.headers + 0x1000, parsed.end + 0x1000, CODE + 0x1000));
        assert_eq!(moved.addressing, Addressing::Fixed);
        assert_eq!(parsed.clone().moved(abi.task_end() - CODE, abi), None);
        let empty = Image { segments: Vec::new(), ..parsed };
        assert_eq!(empty.extent(), sake_linux_core::stat::Span::default());
    }
}

proptest! {
    #[test]
    fn any_bytes_parse_without_panicking(headers in proptest::collection::vec(proptest::array::uniform6(prop_oneof![0u64..8, any::<u32>().prop_map(u64::from), any::<u64>(), Just(CODE)]), 0..4), len in 0..0x3000usize, edits in proptest::collection::vec((0..200usize, any::<u8>()), 0..6), abi in prop::sample::select(ABIS.to_vec())) {
        let mut exe = image(abi, &headers, len);
        for (at, value) in edits {
            if let Some(byte) = exe.get_mut(at) { *byte = value; }
        }
        if let Ok(image) = parse(&exe, abi) {
            let mut free = 0;
            for segment in &image.segments {
                let start = segment.start;
                prop_assert!(start >= free && start.is_multiple_of(PAGE));
                free = start.saturating_add(u64::try_from(segment.contents.len()).unwrap()).saturating_add(segment.zeroes);
                prop_assert!(free.is_multiple_of(PAGE) && free <= abi.task_end());
            }
        }
    }
}
