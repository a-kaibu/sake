use proptest::prelude::*;
use weezl::BitOrder;
use weezl::decode::Decoder;

use super::{Colors, TRAILER, Table, data, header, image};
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

/// 絵ごとに決めた色と番号で、ファイルを書く。
fn written(size: Size, global: Option<&[u32]>, frames: &[(Option<&[u32]>, Vec<u8>)]) -> Vec<u8> {
    let mut out = header(size, global.and_then(Table::new)).unwrap();
    for (own, indices) in frames {
        let picked = match own {
            Some(own) if Some(*own) == global => Colors::Shared(Table::new(own).unwrap()),
            Some(own) => Colors::Own(Table::new(own).unwrap()),
            None => Colors::Global,
        };
        out.extend(image(size, picked).unwrap());
        out.extend(data(indices, picked).unwrap());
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

proptest! {
    /// 書いた画素を別の展開器で戻すと元の番号になり、ファイルは GIF として読める。
    #[test]
    fn a_written_picture_is_read_back(
        (colors, indices) in (1usize..=256).prop_flat_map(|count| (Just(vec![0xff10_2030_u32; count]), proptest::collection::vec(0..=u8::try_from(count.checked_sub(1).unwrap()).unwrap(), 1..6000))),
    ) {
        let size = Size { width: u32::try_from(indices.len()).unwrap(), height: 1 };
        let picked = Colors::Own(Table::new(&colors).unwrap());
        let picture = data(&indices, picked).unwrap();
        let mut blocks = picture.as_slice();
        let mut joined = Vec::new();
        while let Some((&length, rest)) = blocks.split_first() {
            let (block, rest) = rest.split_at(usize::from(length));
            joined.extend_from_slice(block);
            blocks = rest;
        }
        let bits = *image(size, picked).unwrap().last().unwrap();
        let decoded = Decoder::new(BitOrder::Lsb, bits).decode(&joined).unwrap();
        prop_assert_eq!(&decoded, &indices);
        let file = written(size, None, &[(Some(&colors), indices)]);
        prop_assert_eq!(File::read(&file).map(|file| file.container).ok(), Some(Container::Gif));
    }
}
