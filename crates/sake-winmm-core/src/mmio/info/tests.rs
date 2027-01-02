//! MMIOINFO のバイトの形の性質。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_winapi::word::Word;

use sake_winapi::invoke::Argument;

use super::{WIDE_LEN, error_ret_at, len, lparam};
use crate::mmio::{File, INFO_WORDS};

proptest! {
    /// どちらの幅でも、書いたバイトは同じ状態に戻り、大きさと wErrorRet の位置は欄の並びのとおり。使う番地の欄が 4 GB 以上なら拒む。
    #[test]
    fn prop_info_bytes_round_trip(words in prop::array::uniform32(any::<u32>()), handle in any::<u32>(), encoding in prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]) {
        let mut taken = [0; INFO_WORDS];
        for (to, from) in taken.iter_mut().zip(words) {
            *to = from;
        }
        let file = File::from_words(taken);
        let word = if encoding == Encoding::Wide { Word::Wide } else { Word::Narrow };
        let mut bytes = file.bytes(handle, word);
        prop_assert_eq!(bytes.len(), len(word));
        let back = File::from_bytes(&bytes, word);
        prop_assert_eq!(back, Some(file));
        let short = File::from_bytes(bytes.get(1..).unwrap_or_default(), word);
        prop_assert_eq!(short, None);
        let error = bytes.get(usize::try_from(error_ret_at(word)).unwrap_or(usize::MAX)..).and_then(|rest| rest.first_chunk::<4>()).copied();
        prop_assert_eq!(error, Some([0; 4]));
        if encoding == Encoding::Wide {
            prop_assert_eq!(len(word), WIDE_LEN);
            if let Some(high) = bytes.get_mut(36) {
                *high = 1;
            }
            let high = File::from_bytes(&bytes, word);
            prop_assert_eq!(high, None);
        }
    }

    /// 32 ビットは値のまま、x64 は符号つきなら符号を広げる。
    #[test]
    fn prop_lparams_are_widened(value in any::<u32>(), signed in any::<bool>()) {
        let narrow = lparam(value, signed, Word::Narrow);
        prop_assert_eq!(narrow, Argument::Value(value));
        let wide = lparam(value, signed, Word::Wide);
        let want = if signed { i64::from(value.cast_signed()).cast_unsigned() } else { u64::from(value) };
        prop_assert_eq!(wide, Argument::LongPtr(want));
    }
}
