//! Base64 の書き方が読み方で元に戻ること。Windows 実機との照合は guest/crypt*.c の縦断試験。

use proptest::prelude::*;

use super::{Alphabet, blank, read, written};

/// 0 から 200 バイトの全ての長さで、どちらの字と行の終わりでも、書いた文字列は元のバイトに読み戻る。
#[test]
fn every_length_reads_back() {
    let data: Vec<u8> = (0..200u16).map(|at| u8::try_from(at * 37 % 256).unwrap()).collect();
    for len in 0..=data.len() {
        for alphabet in [Alphabet::Standard, Alphabet::Url] {
            for eol in [b"\r\n".as_slice(), b"\n", b""] {
                let text = written(&data[..len], alphabet, eol);
                assert_eq!(read(&text, alphabet, false).as_deref(), Some(&data[..len]), "{alphabet:?} {len}");
                assert_eq!(read(&text, alphabet, true).as_deref(), Some(&data[..len]), "{alphabet:?} {len} STRICT");
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どのバイトでも、書いた文字列は空白を挟んでも元のバイトに読み戻る。
    #[test]
    fn written_text_reads_back_through_blanks(data in proptest::collection::vec(any::<u8>(), 0..300), url in any::<bool>(), gaps in proptest::collection::vec((any::<proptest::sample::Index>(), prop_oneof![Just(b' '), Just(b'\t'), Just(b'\r'), Just(b'\n')]), 0..8)) {
        let alphabet = if url { Alphabet::Url } else { Alphabet::Standard };
        let mut text = written(&data, alphabet, b"\r\n");
        for (at, gap) in gaps {
            text.insert(at.index(text.len().saturating_add(1)), gap);
        }
        prop_assert_eq!(read(&text, alphabet, false), Some(data));
    }

    /// どんなバイト列を読んでも落ちず、読めたバイトは字の 4 分の 3 より多くない。
    #[test]
    fn any_text_is_answered(text in proptest::collection::vec(any::<u8>(), 0..100), strict in any::<bool>()) {
        if let Some(bytes) = read(&text, Alphabet::Standard, strict) {
            prop_assert!(bytes.len() <= text.len().saturating_mul(3).div_ceil(4));
        }
    }

    /// 空白は ASCII の空白の字から改頁を除いたもの。
    #[test]
    fn blanks_are_ascii_white_space_without_form_feed(unit in any::<u8>()) {
        prop_assert_eq!(blank(unit), unit.is_ascii_whitespace() && unit != 0x0C);
    }
}
