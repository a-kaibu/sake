use proptest::prelude::*;
use weezl::BitOrder;
use weezl::decode::Decoder;

use super::{TRAILER, Table, data, header, image};
use crate::Size;
use crate::file::{Container, File};

const NAMED: [u32; 8] = [0xff00_0000, 0xffff_0000, 0xff00_ff00, 0xff00_00ff, 0xffff_ffff, 0x0012_3456, 0xff80_8080, 0x80ab_cdef];
const CLEAR: [u32; 3] = [0, 0x00ff_0000, 0xff00_00ff];

/// 実機の記録の C の乱数で作る絵の番号。
fn noise(size: Size, colors: u32, mut seed: u32) -> Vec<u8> {
    (0..size.width.checked_mul(size.height).unwrap())
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            u8::try_from((seed >> 16).checked_rem(colors).unwrap()).unwrap()
        })
        .collect()
}

/// 実機の記録の、`step` ごとに変わる絵の番号。
fn stripes(size: Size, colors: u32, step: u32) -> Vec<u8> {
    (0..size.width.checked_mul(size.height).unwrap()).map(|at| u8::try_from(at.checked_mul(step).unwrap().div_euclid(3).checked_rem(colors).unwrap()).unwrap()).collect()
}

/// 絵ごとに決めた色と番号で、エンコーダーと同じく前の絵の局所の表と透過色を引き継いでファイルを書く。
fn written(size: Size, global: Option<&[u32]>, frames: &[(Option<&[u32]>, Vec<u8>)]) -> Vec<u8> {
    let whole = global.and_then(Table::new);
    let mut out = header(size, whole).unwrap();
    let mut local = None;
    let mut transparent = whole.and_then(Table::transparent);
    for (own, indices) in frames {
        let palette = own.and_then(Table::new);
        if let Some(palette) = palette {
            local = Some(palette).filter(|palette| palette.differs(whole));
            transparent = palette.transparent().or(transparent);
        }
        out.extend(image(size, palette, local, transparent).unwrap());
        out.extend(data(indices, palette).unwrap());
    }
    out.push(TRAILER);
    out
}

#[test]
fn windows_files_are_reproduced() {
    let many: Vec<u32> = (0..256).map(|at| 0xff00_0000 | (at * 0x0001_0203)).collect();
    let size = |width, height| Size { width, height };
    let (four, three, sixteen) = (&NAMED[..4], &NAMED[1..4], &many[..16]);
    let random = |at: Size, colors: &[u32], seed| noise(at, u32::try_from(colors.len()).unwrap(), seed);
    let small = size(5, 4);
    let striped = size(5, 3);
    let local = |at: Size, colors: &[u32], step| written(at, None, &[(Some(colors), stripes(at, u32::try_from(colors.len()).unwrap(), step))]);
    let files = [
        (written(small, Some(four), &[(Some(three), random(small, three, 1))]), 59, 0x9903_6b1f),
        (written(small, None, &[(Some(four), random(small, three, 1)), (Some(three), random(small, three, 2))]), 80, 0xa008_21bc),
        (written(small, Some(four), &[(None, random(small, four, 1)), (Some(four), random(small, four, 2))]), 78, 0xb8fa_86a8),
        (written(size(16, 8), None, &[(Some(sixteen), random(size(16, 8), sixteen, 1))]), 165, 0xb292_2675),
        (written(size(1, 1), None, &[(Some(four), random(size(1, 1), four, 1))]), 41, 0xe243_5031),
        (written(size(4, 2), None, &[(Some(&CLEAR), random(size(4, 2), &CLEAR, 1))]), 51, 0x0c86_9fd5),
        (written(size(40, 20), None, &[(Some(sixteen), random(size(40, 20), sixteen, 1))]), 598, 0x9783_5a58),
        (written(size(96, 85), None, &[(Some(&many), random(size(96, 85), &many, 1))]), 11973, 0x914a_6f0b),
        (local(striped, four, 5), 46, 0x24f0_91e7),
        (local(striped, &NAMED[..5], 5), 57, 0x30d0_0142),
        (local(striped, &NAMED[..2], 5), 45, 0x5fa3_2e24),
        (local(striped, &NAMED, 5), 68, 0xe064_c290),
        (written(striped, Some(four), &[(None, stripes(striped, 4, 5))]), 55, 0x46f0_7007),
        (written(striped, Some(four), &[(Some(four), stripes(striped, 4, 5))]), 46, 0x0610_537c),
        (local(size(64, 32), four, 0), 84, 0x5727_8796),
        (local(size(64, 64), &NAMED, 7), 483, 0x8d4b_09a7),
    ];
    for (at, (file, length, crc)) in files.into_iter().enumerate() {
        assert_eq!((file.len(), zlib_rs::crc32::crc32(0, &file)), (length, crc), "file {at}");
    }
}

/// 透過色は絵の表のもの、無ければ全体の表のもの。局所の表は書くバイトが違うときだけ。
#[test]
fn transparency_and_local_tables_match_windows() {
    let base = [0xff00_0000, 0xffff_0000, 0xff00_ff00, 0xff00_0000];
    let clear = [0xff00_0000, 0x00ff_0000, 0xff00_ff00, 0xff00_0000];
    let later = [0xff00_0000, 0xffff_0000, 0x0000_ff00, 0xff00_0000];
    let other = [0xffff_ffff, 0xff80_8080, 0xff00_00ff];
    let zero = [0xff00_0000, 0xffff_0000, 0xff00_ff00, 0x0000_0000];
    let size = Size { width: 3, height: 2 };
    let indices = || vec![0, 1, 0, 1, 0, 1];
    let file = |global: &[u32], frame: &[u32]| {
        let file = written(size, Some(global), &[(Some(frame), indices())]);
        (file.len(), zlib_rs::crc32::crc32(0, &file))
    };
    let translucent = [0xff00_0000, 0x80ff_0000, 0xff00_ff00, 0xff00_0000];
    let other_clear = [0xffff_ffff, 0xff80_8080, 0x0000_00ff];
    let high = [0xff00_0000, 0xffff_0000, 0xff00_ff00, 0x00ff_ffff];
    let measured: [(&[u32], &[u32], (usize, u32)); 11] = [
        (&base, &translucent, (42, 0xc9a2_4a00)),
        (&base, &clear, (50, 0x7f8e_28bf)),
        (&clear, &base, (50, 0x7f8e_28bf)),
        (&base, &base[..3], (42, 0xc9a2_4a00)),
        (&base[..3], &base, (42, 0xc9a2_4a00)),
        (&zero, &zero[..3], (50, 0x0b3a_2e4e)),
        (&clear, &other, (62, 0xbc64_9b6e)),
        (&clear, &other_clear, (62, 0xaf4c_a21d)),
        (&clear, &later, (50, 0xdcd8_ae16)),
        (&later, &clear, (50, 0x7f8e_28bf)),
        (&high, &other[..2], (62, 0x17d3_a791)),
    ];
    for (at, (global, frame, expected)) in measured.into_iter().enumerate() {
        assert_eq!(file(global, frame), expected, "case {at}");
    }
}

/// 表より大きい番号は、下の表のビット数だけを使う。
#[test]
fn indices_past_the_table_are_cut_like_windows() {
    let four = &NAMED[..4];
    let measured = [(4, (42, 0x76aa_8933)), (9, (43, 0x25b2_beef)), (255, (43, 0x8fbb_7664))];
    for (value, expected) in measured {
        let file = written(Size { width: 3, height: 2 }, None, &[(Some(four), vec![0, 1, 2, 3, value, 1])]);
        assert_eq!((file.len(), zlib_rs::crc32::crc32(0, &file)), expected, "value {value}");
    }
}

proptest! {
    /// 書いた画素を別の展開器で戻すと元の番号になり、ファイルは GIF として読める。
    #[test]
    fn a_written_picture_is_read_back(
        (colors, indices) in (1usize..=256).prop_flat_map(|count| (Just(vec![0xff10_2030_u32; count]), proptest::collection::vec(0..=u8::try_from(count.checked_sub(1).unwrap()).unwrap(), 1..6000))),
    ) {
        let size = Size { width: u32::try_from(indices.len()).unwrap(), height: 1 };
        let palette = Table::new(&colors);
        let picture = data(&indices, palette).unwrap();
        let mut blocks = picture.as_slice();
        let mut joined = Vec::new();
        while let Some((&length, rest)) = blocks.split_first() {
            let (block, rest) = rest.split_at(usize::from(length));
            joined.extend_from_slice(block);
            blocks = rest;
        }
        let bits = *image(size, palette, palette, None).unwrap().last().unwrap();
        let decoded = Decoder::new(BitOrder::Lsb, bits).decode(&joined).unwrap();
        prop_assert_eq!(&decoded, &indices);
        let file = written(size, None, &[(Some(&colors), indices)]);
        prop_assert_eq!(File::read(&file).map(|file| file.container).ok(), Some(Container::Gif));
    }
}
