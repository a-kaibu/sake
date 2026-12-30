//! ハンドルのファイルの種類 (`file_type`) の性質。Windows 実機との照合は guest/fileinfo.c の縦断試験。

use sake_core::host::Stream;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::handles::{Object, ThreadRef};

use super::{FILE_TYPE_CHAR, FILE_TYPE_PIPE, file_type};

/// 標準入力は端末、標準出力と標準エラーは流れで、他の DLL のものは断り、残りは種類が無い。
#[kani::proof]
#[kani::unwind(5)]
fn file_types() {
    let value: u32 = kani::any();
    assert_eq!(file_type(Some(Object::Null)), Ok(Some(FILE_TYPE_CHAR)));
    for stream in [Stream::Out, Stream::Err] {
        assert_eq!(file_type(Some(Object::ConsoleOutput(stream))), Ok(Some(FILE_TYPE_PIPE)));
    }
    for other in [Object::Desktop, Object::Station] {
        assert_eq!(file_type(Some(other)), Err(Kernel32Case::RegistryKeyHandle));
    }
    for own in [None, Some(Object::Thread(ThreadRef { id: value, access: value })), Some(Object::Process(value))] {
        assert_eq!(file_type(own), Ok(None));
    }
}
