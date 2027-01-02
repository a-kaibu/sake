//! 名前を読む関数の性質。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::word::Word;
use sake_winapi::portable::MmioInfoAt;
use sake_winapi::args::{Flags, FromArg, Ansi, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::{Open, StringToFourcc, read_name};
use crate::mmio::fourcc::fourcc;
use crate::mmio::run::{Handling, Reach, Reached};
use crate::mmio::table::Mmio;
use crate::testing::Window;

proptest! {
    /// ASCII の名前は、ANSI と UTF-16 のどちらで書いても同じバイトで読める。開くと手続きの番地か最後のエラーを頼む。
    #[test]
    fn prop_names_are_read_as_ansi(name in "[a-z]{0,12}", encoding in prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]) {
        let mut memory = Window::default();
        let mut mmio = Mmio::default();
        let mut bytes: Vec<u8> = if encoding == Encoding::Wide { name.encode_utf16().flat_map(u16::to_le_bytes).collect() } else { name.clone().into_bytes() };
        bytes.extend([0, 0]);
        let mut guest = Guest::sole(&mut memory);
        guest.write(Va::new(0x100), &bytes).unwrap();
        prop_assert_eq!(read_name(&mut guest, Va::new(0x100), encoding, CodePage::Western).unwrap(), name.into_bytes());
        let state = Handling { guest, mmio: &mut mmio, code_page: CodePage::Western, word: Word::Narrow };
        let args = (Va::new(0x100), MmioInfoAt::from_arg(0), Flags::from_arg(0));
        let asked = if encoding == Encoding::Wide { Open::<Wide>::start(state, args) } else { Open::<Ansi>::start(state, args) };
        prop_assert!(matches!(asked.unwrap(), Step::Ask(Reach::Error(WinError::SUCCESS), _)));
    }

    /// FOURCC は名前の初めの 4 文字で、大文字にするのを初めて頼まれれば最後のエラーを変える。
    #[test]
    fn prop_fourccs_are_spelled(name in "[a-z]{1,8}", upper: bool) {
        let mut memory = Window::default();
        let mut mmio = Mmio::default();
        let mut bytes = name.clone().into_bytes();
        bytes.push(0);
        Guest::sole(&mut memory).write(Va::new(0x100), &bytes).unwrap();
        let flags = Flags::from_arg(if upper { 0x10 } else { 0 });
        let args = (Va::new(0x100), flags);
        let state = Handling { guest: Guest::sole(&mut memory), mmio: &mut mmio, code_page: CodePage::Western, word: Word::Narrow };
        let Step::Ask(Reach::Error(WinError::SUCCESS), spelling) = StringToFourcc::<Ansi>::start(state, args).unwrap() else {
            return Err(TestCaseError::fail("初めての呼び出しは最後のエラーを 0 にする"));
        };
        let state = Handling { guest: Guest::sole(&mut memory), mmio: &mut mmio, code_page: CodePage::Western, word: Word::Narrow };
        let done = StringToFourcc::<Ansi>::resume(state, spelling, Reached::Set).unwrap();
        let error = upper.then_some(WinError::SXS_KEY_NOT_FOUND);
        prop_assert_eq!(done, Step::Done(Answer { error, ..Answer::new(fourcc(name.as_bytes(), upper)) }));
    }
}
