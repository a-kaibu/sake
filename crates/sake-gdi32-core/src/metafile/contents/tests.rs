use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{Capacity, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::super::bits::Holding;
use super::super::bits::tests::Added;
use super::super::calls::{Reading, Table};
use super::super::{Format, Metafile};
use super::{
    Taken, Telling, description, get_enh_meta_file_description_a, get_enh_meta_file_description_w, get_enh_meta_file_palette_entries, palette, set_enh_meta_file_bits, taken,
};
use crate::dc::Hgdi;
use crate::testing::Placed;

/// 小さい大きさの 32 ビットの数。
fn number(value: usize) -> u32 {
    u32::try_from(value).unwrap()
}

/// 説明 `units` と色 `colors` を持つ、終わりの記録だけの拡張メタファイル。
fn built(units: &[u16], colors: &[[u8; 4]]) -> Vec<u8> {
    let text: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let header = text.len().wrapping_add(108).next_multiple_of(4);
    let end = colors.len().wrapping_mul(4).wrapping_add(20);
    let mut bytes = vec![0_u8; header.wrapping_add(end)];
    let total = number(bytes.len());
    let mut put = |at: usize, value: u32| bytes[at..at.wrapping_add(4)].copy_from_slice(&value.to_le_bytes());
    put(0, 1);
    put(4, number(header));
    put(40, u32::from_le_bytes(*b" EMF"));
    put(48, total);
    put(60, number(units.len()));
    put(64, 108);
    put(68, number(colors.len()));
    put(header, 14);
    put(header.wrapping_add(4), number(end));
    put(header.wrapping_add(8), number(colors.len()));
    put(header.wrapping_add(12), 16);
    bytes[108..].iter_mut().zip(&text).for_each(|(at, byte)| *at = *byte);
    bytes[header.wrapping_add(16)..].iter_mut().zip(colors.as_flattened()).for_each(|(at, byte)| *at = *byte);
    bytes
}

proptest! {
    #[test]
    fn a_held_length_lies_within_the_bytes(bytes in proptest::collection::vec(any::<u8>(), 0..200), length in 0u32..220, header in 0u32..220) {
        let mut bytes = bytes;
        if bytes.len() >= 88 {
            bytes[..4].copy_from_slice(&1_u32.to_le_bytes());
            bytes[4..8].copy_from_slice(&header.to_le_bytes());
            bytes[40..44].copy_from_slice(b" EMF");
            bytes[48..52].copy_from_slice(&length.to_le_bytes());
        }
        match taken(&bytes) {
            Taken::Held(held) => prop_assert!(held.is_multiple_of(4) && held >= 88 && held <= bytes.len() && held == usize::try_from(length).unwrap() && header <= length),
            Taken::Short => prop_assert!(bytes.len() < 88 || usize::try_from(length).unwrap() > bytes.len()),
            Taken::Foreign => prop_assert!(false),
            Taken::Unmeasured => prop_assert!(header < 88 || header > length || !length.is_multiple_of(4)),
        }
    }

    #[test]
    fn a_description_reads_back(units in proptest::collection::vec(any::<u16>(), 0..20)) {
        prop_assert_eq!(description(&built(&units, &[])), Some(units));
    }

    #[test]
    fn a_palette_reads_back(units in proptest::collection::vec(any::<u16>(), 0..9), colors in proptest::collection::vec(any::<[u8; 4]>(), 0..9)) {
        let bytes = built(&units, &colors);
        prop_assert_eq!(palette(&bytes), Some(colors.as_flattened()));
        prop_assert_eq!(taken(&bytes), Taken::Held(bytes.len()));
    }
}

const HANDLE: Hgdi = Hgdi(5);
const OUT: u32 = 0x1000;

struct Model(Metafile);

impl Table for Model {
    fn metafile(&self, handle: Hgdi) -> Option<&Metafile> {
        (handle == HANDLE).then_some(&self.0)
    }
}

fn memory(bytes: &[u8]) -> Placed {
    Placed((OUT..).zip(bytes.iter().copied()).collect())
}

fn read(memory: &Placed, length: usize) -> Vec<u8> {
    (OUT..).take(length).map(|at| memory.0.get(&at).copied().unwrap()).collect()
}

proptest! {
    /// 短い入れ物には頭だけを書き、その先を変えない。
    #[test]
    fn a_short_buffer_takes_a_prefix(units in proptest::collection::vec(1u16..128, 1..12), colors in proptest::collection::vec(any::<[u8; 4]>(), 1..6), room in 0u32..60) {
        let mut model = Model(Metafile { format: Format::Enhanced, bytes: built(&units, &colors) });
        let narrow: Vec<u8> = units.iter().map(|unit| u8::try_from(*unit).unwrap()).collect();
        let wide: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        let filler = vec![0xAA; 64];
        let args = (HANDLE, Capacity(room), Va::new(OUT));
        let room = usize::try_from(room).unwrap();

        let mut guest = memory(&filler);
        let lent = Telling { reading: Reading { table: &mut model, guest: Guest::sole(&mut guest) }, code_page: CodePage::Western };
        let answer = get_enh_meta_file_description_w(lent, args).unwrap();
        let copied = room.min(units.len());
        prop_assert_eq!(answer, Answer::new(number(copied)));
        prop_assert_eq!(read(&guest, 64), [&wide[..copied.wrapping_mul(2)], &filler[copied.wrapping_mul(2)..]].concat());

        let mut guest = memory(&filler);
        let lent = Telling { reading: Reading { table: &mut model, guest: Guest::sole(&mut guest) }, code_page: CodePage::Western };
        let answer = get_enh_meta_file_description_a(lent, args).unwrap();
        let written = room.min(narrow.len());
        prop_assert_eq!(read(&guest, 64), [&narrow[..written], &filler[written..]].concat());
        prop_assert_eq!(answer == Answer::new(number(narrow.len())), room == 0 || room >= narrow.len());

        let mut guest = memory(&filler);
        let answer = get_enh_meta_file_palette_entries(Reading { table: &mut model, guest: Guest::sole(&mut guest) }, args).unwrap();
        let copied = room.min(colors.len());
        prop_assert_eq!(answer, Answer::new(number(copied)));
        prop_assert_eq!(read(&guest, 64), [&colors.as_flattened()[..copied.wrapping_mul(4)], &filler[copied.wrapping_mul(4)..]].concat());
    }

    /// 長い入れ物から作ると、見出しの言う長さだけを持つ。
    #[test]
    fn set_bits_keeps_the_stated_length(units in proptest::collection::vec(any::<u16>(), 0..8), extra in 0usize..16) {
        let bytes = built(&units, &[]);
        let mut given = bytes.clone();
        given.resize(bytes.len().wrapping_add(extra), 0x55);
        let mut guest = memory(&given);
        let mut files = Added::default();
        let lent = Holding { files: &mut files, guest: Guest::sole(&mut guest) };
        let answer = set_enh_meta_file_bits(lent, (DataLength(number(given.len())), Va::new(OUT))).unwrap();
        prop_assert_eq!(answer, Answer::new(1));
        prop_assert_eq!(files.0, vec![Metafile { format: Format::Enhanced, bytes }]);
    }
}
