//! 流れの STATSTG。

use sake_winapi::word::Word;

/// STATSTG の種類 STGTY_STREAM。
const STGTY_STREAM: u32 = 2;
/// STATSTG の大きさ (32 ビット)。
pub const STATSTG: usize = 72;

/// 大きさ `size` の流れの STATSTG。
///
/// # 契約
/// - 後: 種類が STGTY_STREAM、大きさが `size`、名前・時刻・旗・CLSID は全て 0 @kani(ole_stream_status) @test(sake::guests olestream::the_default_host_matches_windows)
#[must_use]
pub const fn status(size: u32) -> [u8; STATSTG] {
    let [k0, k1, k2, k3] = STGTY_STREAM.to_le_bytes();
    let [s0, s1, s2, s3] = size.to_le_bytes();
    let mut out = [0; STATSTG];
    let [_, _, _, _, a0, a1, a2, a3, b0, b1, b2, b3, ..] = &mut out;
    (*a0, *a1, *a2, *a3) = (k0, k1, k2, k3);
    (*b0, *b1, *b2, *b3) = (s0, s1, s2, s3);
    out
}

/// 大きさ `size` の流れの STATSTG の語。pwcsName が番地の幅なので、x64 はその分の語と cbSize の前の詰め物が増える。
///
/// # 契約
/// - 後: 種類が STGTY_STREAM、大きさが `size`、他は 0 の 72 (x64 は 80) バイトの語 @test(a_status_names_the_type_and_size)
#[must_use]
pub fn status_words(width: Word, size: u32) -> Vec<u32> {
    let (name, padding): (usize, usize) = match width {
        Word::Narrow => (1, 0),
        Word::Wide => (2, 1),
    };
    let mut words = vec![0; name];
    words.push(STGTY_STREAM);
    words.extend(core::iter::repeat_n(0, padding));
    words.push(size);
    // cbSize の上の語、3 つの時刻 (6 語)、grfMode、grfLocksSupported、clsid (4 語)、grfStateBits、reserved。
    words.extend(core::iter::repeat_n(0, 15));
    words
}

#[cfg(kani)]
mod proofs;
