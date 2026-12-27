//! 文字コードの変換の性質。

use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};

use super::oem437::{oem437_byte, oem437_unit};
use super::utf8::{decode, encode, encode_step, step, wide_units};
use super::western::{self, decompose, western, western_fit, western_unit};
use super::cp932::{self, Invalid, decode_one};
use super::{CodePage, Encoded, encode_into, resolved, widen};

proptest! {
    /// 正しい UTF-8 は標準ライブラリと同じ UTF-16 になり、変え直すと同じバイトになる。
    #[test]
    fn valid_text_goes_there_and_back(text in ".{0,40}") {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let decoded = decode(text.as_bytes(), None);
        prop_assert_eq!(&decoded.units, &wide);
        prop_assert!(!decoded.invalid && !decoded.short);
        let filled = encode(&wide, None);
        prop_assert_eq!(filled.bytes.as_slice(), text.as_bytes());
        prop_assert!(!filled.invalid && !filled.short);
    }

    /// 入れ物があるときの答えは、大きさを問うた答えの先頭で、入りきらなければ足りない。
    #[test]
    fn a_buffer_takes_a_prefix(bytes in proptest::collection::vec(any::<u8>(), 0..24), units in proptest::collection::vec(any::<u16>(), 0..16), room in 0usize..32) {
        let all = decode(&bytes, None);
        let some = decode(&bytes, Some(room));
        prop_assert!(all.units.starts_with(&some.units) && some.units.len() == all.units.len().min(room));
        prop_assert_eq!(some.short, all.units.len() > room);
        prop_assert_eq!(some.invalid, all.invalid);
        let all = encode(&units, None);
        let some = encode(&units, Some(room));
        prop_assert!(all.bytes.starts_with(&some.bytes) && some.bytes.len() <= room);
        prop_assert_eq!(some.short, all.bytes.len() > room);
        prop_assert_eq!(some.invalid, all.invalid);
    }

    /// 一つの文字の読み書きは、列の中だけを読む。組にならない代用のほかは、書いたバイトが読んだ単位に戻る。
    #[test]
    fn one_character_at_a_time(bytes in proptest::collection::vec(any::<u8>(), 1..8), units in proptest::collection::vec(any::<u16>(), 1..4)) {
        let read = step(&bytes).absent(Absent::NotFound, super::utf8::Step { scalar: 0, len: 0, invalid: true });
        prop_assert!(read.len >= 1 && read.len <= bytes.len());
        let (_, count) = wide_units(read.scalar);
        prop_assert!(count == 1 || count == 2);
        if let Some(written) = encode_step(&units) {
            prop_assert!(written.read >= 1 && written.read <= units.len() && written.len >= 1 && written.len <= 4);
            if !written.invalid {
                let back = decode(written.bytes.get(..written.len).absent_default(Absent::PastEnd), None).units;
                prop_assert_eq!(Some(back.as_slice()), units.get(..written.read));
            }
        }
    }

    /// 1252 と 437 のバイトは文字になって同じバイトに戻る。似た文字への置き換えは表の文字を変えず、分けた文字は
    /// ASCII の字と結合する記号になる。
    #[test]
    fn single_byte_pages_go_there_and_back(byte in any::<u8>(), unit in any::<u16>(), best_fit in any::<bool>()) {
        prop_assert_eq!(western(western_unit(byte)), Some(byte));
        prop_assert_eq!(western_fit(western_unit(byte)), byte);
        prop_assert_eq!(oem437_byte(oem437_unit(byte)), Some(byte));
        let expected = match western(unit) {
            Some(byte) => Encoded::One(byte),
            None if best_fit && western_fit(unit) != b'?' => Encoded::One(western_fit(unit)),
            None => Encoded::Default,
        };
        prop_assert_eq!(western::encode(unit, best_fit), expected);
        if let Some([base, mark]) = decompose(unit) {
            prop_assert!(u8::try_from(base).is_ok_and(|b| b.is_ascii_alphabetic()) && (0x0300..0x0370).contains(&mark));
        }
    }
}

/// どの UTF-16 の単位も、932 の ANSI で一バイトか二バイトになる (Kani の `every_unit_has_japanese_bytes` と同じ性質)。
#[test]
fn every_unit_has_japanese_ansi_bytes() {
    for unit in 0..=u16::MAX {
        super::japanese_ansi_holds(unit);
    }
}

/// 二つの既定のコードページ。
fn code_page() -> impl Strategy<Value = CodePage> {
    prop::sample::select(vec![CodePage::Japanese, CodePage::Western])
}

proptest! {
    /// 既定のコードページは名前から戻り、CP_ACP・CP_OEMCP・CP_THREAD_ACP だけが地域の番号になる。
    #[test]
    fn default_pages_have_names_and_numbers(page in code_page(), number in 4u32.., text in "[0-9]{0,5}") {
        prop_assert_eq!(CodePage::from_name(page.name()), Some(page));
        prop_assert_eq!(CodePage::from_name(&text).is_some(), text == "932" || text == "1252");
        prop_assert_eq!([0, 1, 3].map(|number| resolved(number, page)), [page.number(), page.oem(), page.number()]);
        prop_assert_eq!(resolved(number, page), number);
    }

    /// 932 の列は、一文字ずつ読んだものを並べたもので、一文字は一つか二つのバイトを使う。
    #[test]
    fn japanese_text_is_read_one_character_at_a_time(bytes in proptest::collection::vec(any::<u8>(), 0..16), invalid in prop::sample::select(vec![Invalid::Replace, Invalid::Fail])) {
        let mut rest = bytes.as_slice();
        let mut units = Ok(Vec::new());
        while let (Some((first, tail)), Ok(found)) = (rest.split_first(), units.as_mut()) {
            match decode_one(*first, tail, invalid) {
                Ok((unit, next)) => {
                    prop_assert!(tail.ends_with(next) && next.len().saturating_add(1) >= tail.len());
                    found.push(unit);
                    rest = next;
                }
                Err(refused) => units = Err(refused),
            }
        }
        prop_assert_eq!(&cp932::decode(&bytes, invalid), &units);
        prop_assert_eq!(widen(&bytes, CodePage::Japanese, invalid), units.ok());
    }

    /// 入れ物に入りきらなければ、切れない文字だけを先頭から書いて足りないと答える。似た文字に置き換えずに書けた文字は、読み直すと戻る。
    #[test]
    fn a_small_buffer_takes_whole_characters(text in "[a-zあ-んア-ン漢字é]{0,12}", page in code_page(), room in 0usize..30) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let all = encode_into(&units, page, false, b'?', None);
        let some = encode_into(&units, page, false, b'?', Some(room));
        prop_assert!(!all.short && all.bytes.starts_with(&some.bytes) && some.bytes.len() <= room);
        prop_assert_eq!(some.short, all.bytes.len() > room);
        prop_assert!(!some.short || some.bytes.len().saturating_add(2) > room);
        let whole = widen(&some.bytes, page, Invalid::Fail);
        prop_assert!(whole.is_some_and(|whole| all.used || units.starts_with(&whole)));
    }
}
