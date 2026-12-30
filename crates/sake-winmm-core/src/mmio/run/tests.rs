//! 進め方の性質。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::word::Word;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Step};

use super::{Before, Handling, Job, Kernel, advance};
use crate::mmio::table::{Hmmio, Mmio, Opened};
use crate::mmio::want::{Call, Device};
use crate::mmio::{File, INFO_WORDS};
use crate::testing::Window;

proptest! {
    /// 入れ物の中の mmioSeek は、何も頼まずに新しい位置を返し、状態を表に置く。
    #[test]
    fn prop_a_seek_answers_the_position(at in 0_u32..64, size in 64_u32..128) {
        let mut memory = Window::default();
        let mut mmio = Mmio::default();
        let handle = mmio.issue().unwrap();
        let mut file = File::from_words([0; INFO_WORDS]);
        (file.buffer, file.size, file.next, file.end_read, file.end_write) = (0x100, size, 0x100, 0x100_u32.wrapping_add(size), 0x100_u32.wrapping_add(size));
        let opened = Opened { file, device: Device::Memory };
        mmio.keep(handle, opened);
        let mut state = Handling { guest: Guest::sole(&mut memory), mmio: &mut mmio, code_page: CodePage::Western, word: Word::Narrow };
        let job = Job::on(handle.0, Call::Seek { offset: at, origin: 0 }, opened, Before::default());
        prop_assert_eq!(advance(&mut state, job).unwrap(), Step::Done(Answer::new(at)));
        prop_assert_eq!(mmio.opened(Hmmio(handle.0)).unwrap().unwrap().file.next, 0x100_u32.wrapping_add(at));
    }

    /// kernel32 の関数の名前は、書き出す名前。
    #[test]
    fn prop_kernel_names_are_the_exported_names(at in 0_usize..8) {
        let all = [
            Kernel::CreateFile,
            Kernel::GetFileAttributes,
            Kernel::DeleteFile,
            Kernel::GetFullPathName,
            Kernel::ReadFile,
            Kernel::WriteFile,
            Kernel::SetFilePointer,
            Kernel::CloseHandle,
        ];
        let names = ["CreateFileA", "GetFileAttributesA", "DeleteFileA", "GetFullPathNameA", "ReadFile", "WriteFile", "SetFilePointer", "CloseHandle"];
        prop_assert_eq!(all[at].name(), names[at]);
    }
}
