//! CancelIo が受けるハンドルの性質。Windows 実機との照合は guest/netmisc.c の縦断試験。

use super::cancellable;
use crate::host::Stream;
use crate::win::cases::Kernel32Case;
use crate::win::handles::{Object, ThreadRef};

/// ファイル・パイプの端・NUL を受け、コンソールと他の DLL のものは断り、無いハンドルとスレッド・プロセスはファイルでない。
#[kani::proof]
#[kani::unwind(5)]
fn cancel_targets() {
    let value: u32 = kani::any();
    assert_eq!(cancellable(Some(Object::Null)), Ok(true));
    for console in [Object::ConsoleOutput(Stream::Out), Object::ConsoleOutput(Stream::Err)] {
        assert_eq!(cancellable(Some(console)), Err(Kernel32Case::CancelConsole));
    }
    for other in [Object::Desktop, Object::Station] {
        assert_eq!(cancellable(Some(other)), Err(Kernel32Case::RegistryKeyHandle));
    }
    for own in [None, Some(Object::Thread(ThreadRef { id: value, access: value })), Some(Object::Process(value))] {
        assert_eq!(cancellable(own), Ok(false));
    }
}
