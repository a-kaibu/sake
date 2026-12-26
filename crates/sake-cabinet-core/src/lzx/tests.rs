//! LZX の展開を、makecab (Windows) で詰めた書庫と、試験で書いた流れで確かめる。

use super::{FRAME, Lzx, slots};
use proptest::prelude::*;

/// 中身の FNV-1a。
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

/// 一つのまとまりを持つ書庫の、窓の大きさと CFDATA の (中身、展開後の大きさ)。
fn folder(cab: &[u8]) -> Option<(u32, Vec<(&[u8], usize)>)> {
    let word = |at: usize| Some(u16::from_le_bytes(*cab.get(at..)?.first_chunk()?));
    let long = |at: usize| Some(u32::from_le_bytes(*cab.get(at..)?.first_chunk()?));
    let mut at = usize::try_from(long(36)?).ok()?;
    let mut blocks = Vec::new();
    for _ in 0..word(40)? {
        let packed = usize::from(word(at.checked_add(4)?)?);
        let start = at.checked_add(8)?;
        let end = start.checked_add(packed)?;
        blocks.push((cab.get(start..end)?, usize::from(word(at.checked_add(6)?)?)));
        at = end;
    }
    Some((u32::from(word(42)? >> 8), blocks))
}

#[test]
fn makecab_folders_expand() {
    let cases: [(&[u8], usize, u64); 6] = [
        (include_bytes!("../../tests/data/small.cab"), 300, 0xf5eb_e0cb_0b35_9075),
        (include_bytes!("../../tests/data/frames.cab"), 100_000, 0x9e11_957d_ae7c_5d04),
        (include_bytes!("../../tests/data/wide.cab"), 83_720, 0x6cda_c214_7a94_ae65),
        (include_bytes!("../../tests/data/noise.cab"), 1500, 0xf947_1013_44b6_0908),
        (include_bytes!("../../tests/data/tiny.cab"), 7, 0x02b6_ea6b_9793_3b30),
        (include_bytes!("../../tests/data/long.cab"), 198_000, 0x3a23_1fbc_597d_4005),
    ];
    for (cab, size, hash) in cases {
        let (window, blocks) = folder(cab).unwrap();
        let mut lzx = Lzx::new(window).unwrap();
        let mut plain = Vec::new();
        for (data, unpacked) in blocks {
            plain.extend(lzx.frame(data, unpacked).unwrap());
        }
        assert_eq!((plain.len(), fnv(&plain)), (size, hash));
    }
}

/// 上のビットから書く流れ。
#[derive(Default)]
struct Writer {
    words: Vec<u8>,
    held: u64,
    count: u32,
}

impl Writer {
    fn put(&mut self, width: u32, value: u32) {
        self.held = (self.held << width) | u64::from(value);
        self.count = self.count.saturating_add(width);
        while self.count >= 16 {
            self.count = self.count.saturating_sub(16);
            self.words.extend(u16::try_from((self.held >> self.count) & 0xFFFF).unwrap().to_le_bytes());
        }
    }

    fn done(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.put(16_u32.saturating_sub(self.count), 0);
        }
        self.words
    }
}

/// 無圧縮のブロックの並びを一つの枠にした流れ。
fn uncompressed(blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let mut head = Writer::default();
        if index == 0 {
            head.put(1, 0);
        }
        head.put(3, 3);
        head.put(24, u32::try_from(block.len()).unwrap());
        // 境目にいれば 16 ビットを足す (見出しは 27 か 28 ビットなので、境目にはならない)。
        out.extend(head.done());
        out.extend([1, 0, 0, 0].repeat(3));
        out.extend(block);
        if block.len() % 2 == 1 {
            out.push(0);
        }
    }
    out
}

proptest! {
    /// 無圧縮のブロックの列は、書いたバイトの並びになる。
    #[test]
    fn a_written_stream_expands_to_what_it_says(blocks in prop::collection::vec(prop::collection::vec(any::<u8>(), 1..50), 1..5)) {
        let plain = blocks.concat();
        let mut lzx = Lzx::new(15).unwrap();
        prop_assert_eq!(lzx.frame(&uncompressed(&blocks), plain.len()), Some(plain));
    }

    /// どんなバイトにも、頼んだ大きさの出力か `None` を返す。
    #[test]
    fn any_bytes_are_answered(bits in 15_u32..=21, frames in prop::collection::vec((prop::collection::vec(any::<u8>(), 0..200), 0..=FRAME), 1..3)) {
        let mut lzx = Lzx::new(bits).unwrap();
        for (data, size) in frames {
            let Some(plain) = lzx.frame(&data, size) else { break };
            prop_assert_eq!(plain.len(), size);
        }
    }
}

#[test]
fn the_slots_cover_the_window() {
    for bits in 0..32 {
        let covered = slots(bits).map(super::base);
        assert_eq!(covered, (15..=21).contains(&bits).then(|| 1 << bits), "{bits}");
        assert_eq!(Lzx::new(bits).is_some(), (15..=21).contains(&bits));
    }
}
/// 枠の終わりが一致の途中に来る大きさは拒む (Windows で測った guest/fdilzx.c の cut.plain と同じ分かれ方)。
#[test]
fn a_frame_may_not_end_inside_a_match() {
    let (window, blocks) = folder(include_bytes!("../../tests/data/small.cab")).unwrap();
    let data = blocks.first().unwrap().0;
    let answered = |size| Lzx::new(window).unwrap().frame(data, size).is_some();
    assert_eq!([15, 17, 21, 44].map(answered), [true; 4]);
    assert_eq!([16, 18, 19, 20, 27, 30, 50, 64, 556].map(answered), [false; 9]);
}
