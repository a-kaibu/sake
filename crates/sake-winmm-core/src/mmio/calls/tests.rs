//! 情報と手続きの関数の性質。

use proptest::prelude::*;
use sake_winapi::word::Word;
use sake_winapi::portable::{CodeAt, MmioInfoAt};
use sake_winapi::args::{Flags, Fourcc, FromArg, MmioHandle};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Operation, Step};

use sake_kernel32_core::codepage::CodePage;

use super::{BuiltIn, InstallProcedure, get_info, set_info};
use crate::mmio::run::Handling;
use crate::mmio::procs::{DISK, MEMORY};
use crate::mmio::table::{Mmio, Opened};
use crate::mmio::want::Device;
use crate::mmio::{File, INFO_WORDS};
use crate::testing::Window;

proptest! {
    /// 書いた MMIOINFO をそのまま取り込めば、状態は変わらない。
    #[test]
    fn prop_info_round_trips(words in any::<[u32; INFO_WORDS]>()) {
        let mut memory = Window::default();
        let mut mmio = Mmio::default();
        let handle = mmio.issue().unwrap();
        let opened = Opened { file: File::from_words(words), device: Device::Memory };
        mmio.keep(handle, opened);
        let args = (MmioHandle::from_arg(handle.0), MmioInfoAt::from_arg(0x100), Flags::from_arg(0));
        let got = get_info(Handling { guest: Guest::sole(&mut memory), mmio: &mut mmio, code_page: CodePage::Western, word: Word::Narrow }, args).unwrap();
        prop_assert_eq!(got.value, 0);
        let set = set_info(Handling { guest: Guest::sole(&mut memory), mmio: &mut mmio, code_page: CodePage::Western, word: Word::Narrow }, args).unwrap();
        prop_assert_eq!(set, Answer::new(0));
        prop_assert_eq!(mmio.opened(handle), Ok(Some(opened)));
    }

    /// 据えた手続きは探せて外せる。据えていない 'MEM ' と 'DOS ' は winmm の中の手続きを尋ねる。
    #[test]
    fn prop_install_answers(code in prop_oneof![Just(DISK), Just(MEMORY), any::<u32>()], procedure in 1_u32..) {
        let mut mmio = Mmio::default();
        let ask = |mmio: &mut Mmio, procedure: u32, flags: u32| {
            InstallProcedure::start(mmio, (Fourcc::from_arg(code), CodeAt::from_arg(procedure), Flags::from_arg(flags))).unwrap()
        };
        let answered = |step: Step<BuiltIn, bool>| match step {
            Step::Done(answer) => Some(answer.value),
            Step::Ask(..) => None,
        };
        let built_in = (code == DISK || code == MEMORY).then_some(BuiltIn { memory: code == MEMORY });
        match ask(&mut mmio, 0, 0x4_0000) {
            Step::Ask(asked, true) => prop_assert_eq!(Some(asked), built_in),
            other @ (Step::Done(_) | Step::Ask(..)) => prop_assert_eq!((built_in, answered(other)), (None, Some(0))),
        }
        prop_assert_eq!(answered(ask(&mut mmio, procedure, 0x1_0000)), Some(procedure));
        prop_assert_eq!(answered(ask(&mut mmio, 0, 0x4_0000)), Some(procedure));
        prop_assert_eq!(answered(ask(&mut mmio, 0, 0x2_0000)), Some(procedure));
        prop_assert_eq!(answered(ask(&mut mmio, 0, 0x2_0000)), Some(0));
    }
}
