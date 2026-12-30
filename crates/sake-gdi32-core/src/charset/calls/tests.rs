use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{Flags, Param};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Translating, translate_charset_info};
use crate::cases::Gdi32Case;
use crate::charset::{CHARSETS, LOCALES};
use crate::testing::Placed;

const OUT: u32 = 0x1000;
const SIGNATURE: u32 = 0x2000;

fn with(at: u32, bytes: &[u8]) -> Placed {
    Placed((at..).zip(bytes.iter().copied()).collect())
}

fn translate(memory: &mut Placed, source: u32, flags: u32, out: u32) -> Result<Answer, Halt> {
    let lent = Translating { pages: CodePage::Western, guest: Guest::sole(memory) };
    translate_charset_info(lent, (Param(source), Va::new(out), Flags(flags)))
}

fn written(memory: &mut Placed) -> Result<[u32; 8], Halt> {
    Guest::sole(memory).words::<8>(Va::new(OUT))
}

proptest! {
    #[test]
    fn a_listed_charset_is_written_whole(at in 0..CHARSETS.len(), high in any::<u16>()) {
        let (charset, page, bits) = CHARSETS[at];
        let mut memory = with(OUT, &[0xAA; 32]);
        prop_assert_eq!(translate(&mut memory, u32::from(high) << 16 | charset, 1, OUT), Ok(Answer::new(1)));
        prop_assert_eq!(written(&mut memory), Ok([charset, page, 0, 0, 0, 0, bits, 0]));
    }

    #[test]
    fn a_pointed_signature_finds_its_set(at in 0..CHARSETS.len()) {
        let (charset, page, bits) = CHARSETS[at];
        let mut memory = with(OUT, &[0; 32]);
        memory.0.extend((SIGNATURE..).zip(bits.to_le_bytes()));
        prop_assert_eq!(translate(&mut memory, SIGNATURE, 3, OUT), Ok(Answer::new(1)));
        prop_assert_eq!(written(&mut memory), Ok([charset, page, 0, 0, 0, 0, bits, 0]));
    }

    #[test]
    fn a_null_output_or_signature_writes_nothing(source in any::<u32>(), flags in 1u32..3) {
        let mut memory = Placed::default();
        prop_assert_eq!(translate(&mut memory, source, flags, 0), Ok(Answer::new(0)));
        prop_assert_eq!(translate(&mut memory, 0, 3, OUT), Ok(Answer::new(0)));
    }

    #[test]
    fn an_unknown_flag_is_an_invalid_parameter(source in any::<u32>(), flags in 0x1001u32..) {
        let answer = translate(&mut Placed::default(), source, flags, OUT);
        prop_assert_eq!(answer.map(|answer| answer.value), Ok(0));
    }

    #[test]
    fn a_locale_with_a_page_writes_the_oem_word(at in 0..LOCALES.len()) {
        let (locale, page) = LOCALES[at];
        prop_assume!(page != 0);
        let mut memory = with(OUT, &[0; 32]);
        prop_assert_eq!(translate(&mut memory, locale, 0x1000, OUT), Ok(Answer::new(1)));
        let words = written(&mut memory);
        prop_assert!(words.is_ok_and(|words| words[1] == page && words[7] == crate::charset::oem_bits(words[6])));
    }
}

#[test]
fn unreadable_and_unwritable_memory_is_refused() {
    let unreadable = Err(Halt::Refused(Gdi32Case::UnreadableSignature.into()));
    assert_eq!(translate(&mut Placed::default(), SIGNATURE, 3, OUT), unreadable);
    let unwritable = Err(Halt::Refused(Gdi32Case::UnwritableOut.into()));
    assert_eq!(translate(&mut Placed::default(), CHARSETS[0].0, 1, OUT), unwritable);
}
