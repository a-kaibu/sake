//! 場所の計算の試験。

use super::Columns;
use super::{Rect, Size, Turn, copy_row, last_mask, paste_row};
use crate::{Depth, Format};

/// Windows の IWICBitmapFlipRotator で測った、2x2 の絵 (0 1 / 2 3) の全ての向き (guest/wicconvert.golden の flip)。
const TURNED: [(u32, [u8; 4]); 16] = [
    (0, [0, 1, 2, 3]),
    (1, [2, 0, 3, 1]),
    (2, [3, 2, 1, 0]),
    (3, [1, 3, 0, 2]),
    (8, [1, 0, 3, 2]),
    (9, [3, 1, 2, 0]),
    (10, [2, 3, 0, 1]),
    (11, [0, 2, 1, 3]),
    (16, [2, 3, 0, 1]),
    (17, [0, 2, 1, 3]),
    (18, [1, 0, 3, 2]),
    (19, [3, 1, 2, 0]),
    (24, [3, 2, 1, 0]),
    (25, [1, 3, 0, 2]),
    (26, [0, 1, 2, 3]),
    (27, [2, 0, 3, 1]),
];

#[test]
fn turns_match_the_measured_pictures() {
    let two = Size { width: 2, height: 2 };
    for (options, expected) in TURNED {
        let turn = Turn::of_options(options);
        assert_eq!(turn.pixels(Format::Gray8, two, &[0, 1, 2, 3]), expected, "{options}");
        assert_eq!((turn.swaps(), turn.keeps()), (options & 1 == 1, expected == [0, 1, 2, 3]), "{options}");
    }
    // 画素の大きさと、行の端数。5x2 の絵の画素ごとの元は矩形の計算と同じ。
    let size = Size { width: 5, height: 2 };
    assert_eq!(Rect::whole(size), Rect { x: 0, y: 0, size });
    for options in 0..32 {
        let turn = Turn::of_options(options);
        let shown = turn.size(size);
        let expected: Vec<u8> = (0..shown.height)
            .flat_map(|y| (0..shown.width).map(move |x| (x, y)))
            .map(|(x, y)| {
                let from = turn.source(size, Rect { x, y, size: Size { width: 1, height: 1 } }).unwrap();
                u8::try_from(from.y * 5 + from.x).unwrap()
            })
            .collect();
        assert_eq!(turn.pixels(Format::Gray8, size, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]), expected);
        for format in [Format::Bgr565, Format::Bgr24, Format::Bgra32, Format::Rgb48, Format::Rgba64] {
            let bytes = usize::from(format.bits() / 8);
            let source: Vec<u8> = (0..10_u8).flat_map(|cell| vec![cell; bytes]).collect();
            let wide: Vec<u8> = expected.iter().flat_map(|&cell| vec![cell; bytes]).collect();
            assert_eq!(turn.pixels(format, size, &source), wide, "{format:?}");
        }
        let nibbles = turn.pixels(Format::Gray4, size, &[0x01, 0x23, 0x40, 0x56, 0x78, 0x90]);
        let mut packed = Vec::new();
        for line in expected.chunks(usize::try_from(shown.width).unwrap()) {
            packed.extend(line.chunks(2).map(|pair| pair[0] << 4 | pair.get(1).copied().unwrap_or(0)));
        }
        assert_eq!(nibbles, packed);
    }
}

/// Windows で測った 8 ビット未満の画素の向きの変換。行のバイトは 0x12, 0x34, 0x56, … と並ぶ。
#[test]
fn narrow_turns_match_windows() {
    let mirrored = Turn::of_options(8);
    let row = |format: Format, width: u32, source: &[u8]| mirrored.pixels(format, Size { width, height: 1 }, source);
    let bytes = [0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0x01];
    let nibbles: [(u32, &[u8]); 8] = [
        (1, &[0x12]),
        (2, &[0x12]),
        (3, &[0x12, 0x14]),
        (4, &[0x43, 0x21]),
        (5, &[0x54, 0x32, 0x16]),
        (6, &[0x65, 0x34, 0x21]),
        (7, &[0x76, 0x34, 0x32, 0x18]),
        (11, &[0xba, 0x98, 0x56, 0x54, 0x32, 0x1c]),
    ];
    for (width, expected) in nibbles {
        assert_eq!(row(Format::Gray4, width, &bytes[..expected.len()]), expected, "{width}");
    }
    assert_eq!(row(Format::Gray2, 2, &[0x12]), [0x40]);
    assert_eq!(row(Format::Gray2, 12, &[0x12, 0x34, 0x56]), [0x95, 0x1c, 0x84]);
    assert_eq!(row(Format::BlackWhite, 9, &[0x12, 0x34]), [0x24, 0x00]);
    // 上下反転は行の並びだけを変え、端数のビットも残る。
    let flipped = Turn::of_options(16);
    assert_eq!(flipped.pixels(Format::BlackWhite, Size { width: 2, height: 2 }, &[0x12, 0x34]), [0x34, 0x12]);
}

#[test]
fn rows_copy_from_any_pixel() {
    let source = [0b1010_0101, 0b1100_0011, 0b0111_1000];
    let copied = |format: Format, x: u32, width: u32, fill: u8| {
        let mut target = [fill; 2];
        copy_row(format, &source, Columns { x, width }, &mut target).map(|()| target)
    };
    let one = Format::Index(Depth::One);
    assert_eq!(copied(one, 0, 11, 0), Some([0b1010_0101, 0b1100_0011]));
    assert_eq!(copied(one, 3, 11, 0), Some([0b0010_1110, 0b0000_0000]));
    assert_eq!(copied(one, 3, 11, 0xff), Some([0b0010_1110, 0b0001_1111]));
    assert_eq!(copied(one, 9, 15, 0xff), Some([0b1000_0110, 0b1111_0001]));
    assert_eq!(copied(one, 9, 16, 0), None);
    assert_eq!(copied(one, 0, 17, 0), None);
    assert_eq!(copied(Format::Gray4, 1, 3, 0), Some([0x5c, 0x30]));
    assert_eq!(copied(Format::Gray2, 9, 3, 0), Some([0b1110_0000, 0]));
    assert_eq!(copied(Format::Gray8, 1, 2, 0), Some([source[1], source[2]]));
    assert_eq!(copied(Format::Gray8, 2, 2, 0), None);
    assert_eq!(copied(Format::Gray8, u32::MAX, u32::MAX, 0), None);
}

/// 写し戻した画素は [`copy_row`] で読め、ほかのビットは変わらない。
#[test]
fn rows_paste_at_any_pixel() {
    for (format, bits) in [(Format::BlackWhite, 1), (Format::Gray2, 2), (Format::Gray4, 4), (Format::Gray8, 8)] {
        let pixels = 32 / bits;
        for (x, width) in (0..pixels).flat_map(|x| (1..=pixels - x).map(move |width| (x, width))) {
            for (source, before) in [([0x5a_u8, 0xc3, 0x96, 0x0f], 0xffff_ffff_u32), ([0xff; 4], 0), ([0xa5, 0x3c, 0x69, 0xf0], 0x1234_5678)] {
                let mut target = before.to_be_bytes();
                assert_eq!(paste_row(format, &source, Columns { x, width }, &mut target), Some(()));
                // 先頭から数えた、写した画素のビット。
                let count = width * bits;
                let mask = u32::MAX.checked_shl(32 - count).unwrap_or(0) >> (x * bits);
                let expected = (u32::from_be_bytes(source) >> (x * bits)) & mask | before & !mask;
                assert_eq!(u32::from_be_bytes(target), expected, "{format:?} {x} {width}");
            }
        }
        assert_eq!(paste_row(format, &[0; 4], Columns { x: 1, width: pixels }, &mut [0; 4]), None);
        assert_eq!(paste_row(format, &[], Columns { x: 0, width: 1 }, &mut [0; 4]), None);
    }
}

/// 足りない源か先は断り、先を変えない。
#[test]
fn short_rows_are_refused() {
    for x in [0, 3] {
        let mut target = [0xa5_u8; 2];
        assert_eq!(copy_row(Format::BlackWhite, &[0xff], Columns { x, width: 9 }, &mut target), None, "源が足りない ({x})");
        assert_eq!(copy_row(Format::BlackWhite, &[0xff; 3], Columns { x, width: 17 }, &mut target), None, "先が足りない ({x})");
        assert_eq!(paste_row(Format::BlackWhite, &[0xff], Columns { x, width: 9 }, &mut target), None, "源が足りない ({x})");
        assert_eq!(paste_row(Format::BlackWhite, &[0xff; 3], Columns { x, width: 17 }, &mut target), None, "先が足りない ({x})");
        assert_eq!(target, [0xa5; 2]);
    }
}

proptest::proptest! {
    /// 何も変えないと言う向きだけが、どの画素も動かさない。
    #[test]
    fn only_the_keeping_turn_keeps_the_picture(options: u32) {
        let (turn, size) = (Turn::of_options(options), Size { width: 3, height: 2 });
        let source = [0, 1, 2, 3, 4, 5];
        let same = turn.size(size) == size && turn.pixels(Format::Gray8, size, &source) == source;
        proptest::prop_assert_eq!(turn.keeps(), same);
    }

    /// 途中の画素へ貼った行は、同じ所を写し取ると元に戻り、ほかのビットは変わらない。
    #[test]
    fn pasted_rows_are_copied_back(
        at in 0..Format::ALL.len(), x in 0_u32..20, width in 1_u32..20,
        source in proptest::collection::vec(proptest::num::u8::ANY, 320), before in proptest::collection::vec(proptest::num::u8::ANY, 640),
    ) {
        let format = Format::ALL[at];
        let columns = Columns { x, width };
        let mut target = before.clone();
        proptest::prop_assert_eq!(paste_row(format, &source, columns, &mut target), Some(()));
        let bytes = usize::try_from(format.row_bytes(width)).unwrap();
        let mut back = vec![0; bytes];
        proptest::prop_assert_eq!(copy_row(format, &target, columns, &mut back), Some(()));
        let mask = last_mask(format, width);
        let last = bytes.saturating_sub(1);
        proptest::prop_assert_eq!(&back[..last], &source[..last]);
        proptest::prop_assert_eq!(back[last] & mask, source[last] & mask);
        let bits = u64::from(format.bits());
        let first = u64::from(x).wrapping_mul(bits);
        let pasted = first..first.wrapping_add(u64::from(width).wrapping_mul(bits));
        for (bit, (&new, &old)) in (0_u64..).step_by(8).zip(target.iter().zip(&before)) {
            for shift in 0..8_u32 {
                if !pasted.contains(&bit.wrapping_add(u64::from(shift))) {
                    proptest::prop_assert_eq!(new.wrapping_shl(shift) & 0x80, old.wrapping_shl(shift) & 0x80);
                }
            }
        }
    }
}
