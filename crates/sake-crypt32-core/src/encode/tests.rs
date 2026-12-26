//! 書いた文字列が、同じ書式の読み方で元に戻ることと、足りない入れ物の切れ方。Windows 実機との照合は sake の guest/crypt*.c の縦断試験。

use proptest::prelude::*;

use super::{pieces, style};
use crate::decode::{Outcome, plan};
use crate::{BINARY, HASH_DATA, NO_CR, NO_CRLF, PERCENT_ESCAPE};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 百分率でない書式で書いた文字列は、同じ番号の書式の読み方で元のバイトに戻る。列の無い十六進と見出しの書式は、行の終わりが
    /// 無くても戻る。
    #[test]
    fn written_text_reads_back(data in proptest::collection::vec(any::<u8>(), 1..90), format in proptest::sample::select(vec![0u32, 1, 3, 4, 5, 0xA, 0xB, 0xC, 9, 0xD]), eol in proptest::sample::select(vec![0u32, NO_CR, NO_CRLF])) {
        let style = style(format | eol).unwrap();
        let text = pieces(&data, style).into_text();
        // 列のある十六進は、行の終わりが無ければ次の行の番地と区切れない。
        if eol == NO_CRLF && matches!(format, 5 | 0xA | 0xB) {
            return Ok(());
        }
        // 16 バイトに足りない行の読み方は、次のバイトを字の列の中まで探す。字の列に二桁の十六進が並ぶデータは戻らない。
        let (_, tail) = data.as_chunks::<16>();
        let hexlike = tail.windows(2).any(|pair| pair.iter().all(u8::is_ascii_hexdigit));
        if matches!(format, 5 | 0xB) && hexlike {
            return Ok(());
        }
        let made = plan(&text, format, Some(data.len()));
        prop_assert_eq!(made.writes.last(), Some(&data));
        let read = matches!(made.outcome, Outcome::Read { length, .. } if length == data.len());
        prop_assert!(read, "{:?}", made.outcome);
    }

    /// 足りない大きさでは、書く字は入れ物を超えず、返す長さは入れ物の大きさか要る長さ。
    #[test]
    fn short_text_fits_the_buffer(data in proptest::collection::vec(any::<u8>(), 1..60), format in 0u32..0x0E, seed in 0usize..4096) {
        let Ok(style) = style(format) else { return Ok(()) };
        let made = pieces(&data, style);
        let needed = made.needed(style);
        // BINARY の空でないデータも他の書式も、要る大きさは 0 でない。
        let capacity = seed.checked_rem(needed).unwrap();
        let (bytes, length) = made.short(capacity);
        prop_assert!(bytes.len() <= capacity);
        prop_assert!(length == capacity || length <= needed);
    }

    /// BINARY の書式は、行の終わり・ハッシュ・百分率の旗が在っても BINARY だけ。
    #[test]
    fn only_the_binary_format_has_no_terminator(format in 0u32..0x0E, extra in proptest::sample::select(vec![0, NO_CR, NO_CRLF, HASH_DATA, PERCENT_ESCAPE])) {
        if let Ok(style) = style(format | extra) {
            prop_assert_eq!(style.is_binary(), format == BINARY);
        }
    }
}
