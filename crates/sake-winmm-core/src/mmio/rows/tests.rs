//! 関数の行の性質。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::word::Word;
use sake_winapi::portable::{MmioInfoAt, SizeT};
use sake_winapi::args::{DataLength, Flags, FromArg, MessageNumber, MmioHandle, Offset, SeekOrigin};
use sake_winapi::guest::{Guest, Va};

use super::{Advance, Ascend, Close, CreateChunk, Descend, Flush, Read, Request, Row, Seek, SendMessage, SetBuffer, Write};
use crate::mmio::run::Handling;
use crate::mmio::table::{Hmmio, Mmio, Opened};
use crate::mmio::want::{Call, Device};
use crate::mmio::{File, INFO_WORDS};
use crate::testing::Window;

/// 引数 `args` の行 `R` の呼び出し。
fn asked<R: Row>(state: &mut Handling<'_>, args: R::Args) -> Call {
    let Request { call, .. } = R::request(state, args).unwrap();
    call
}

proptest! {
    /// 行は引数の通りの呼び出しを頼み、測っていない旗は拒む。
    #[test]
    fn prop_rows_ask_for_their_call(first: u32, second: u32, third: u32) {
        let mut memory = Window::default();
        let mut mmio = Mmio::default();
        let Hmmio(handle) = mmio.issue().unwrap();
        mmio.keep(Hmmio(handle), Opened { file: File::from_words([0; INFO_WORDS]), device: Device::Memory });
        let state = &mut Handling { guest: Guest::sole(&mut memory), mmio: &mut mmio, code_page: CodePage::Western, word: Word::Narrow };
        let file = MmioHandle::from_arg(handle);
        let (size, flags) = (DataLength::from_arg(second), Flags::from_arg(0));
        prop_assert_eq!(asked::<Read>(state, (file, Va::new(first), size)), Call::Read { to: first, count: second });
        prop_assert_eq!(asked::<Write>(state, (file, Va::new(first), size)), Call::Write { from: first, count: second });
        let origin = SeekOrigin::from_arg(second);
        prop_assert_eq!(asked::<Seek>(state, (file, Offset::from_arg(first), origin)), Call::Seek { offset: first, origin: second });
        prop_assert_eq!(asked::<SetBuffer>(state, (file, Va::new(first), size, Flags::from_arg(third))), Call::SetBuffer { buffer: first, size: second });
        prop_assert_eq!(asked::<CreateChunk>(state, (file, Va::new(first), Flags::from_arg(second))), Call::CreateChunk { at: first, flags: second });
        prop_assert_eq!(asked::<Close>(state, (file, flags)), Call::Close { flags: 0 });
        prop_assert_eq!(asked::<Flush>(state, (file, flags)), Call::Flush { flags: 0 });
        prop_assert_eq!(asked::<Advance>(state, (file, MmioInfoAt::from_arg(0), flags)), Call::Advance { given: None, flags: 0 });
        let message = (file, MessageNumber::from_arg(first), SizeT(u64::from(second)), SizeT(u64::from(third)));
        prop_assert_eq!(asked::<SendMessage>(state, message), Call::Send { message: first, first: u64::from(second), second: u64::from(third) });
        prop_assert_eq!(Close::request(state, (file, Flags::from_arg(first | 1))).is_ok(), false);
        let same = Va::new(0x100);
        prop_assert!(Descend::request(state, (file, same, same, flags)).is_err());
        prop_assert!(Ascend::request(state, (file, same, flags)).is_ok());
    }
}
