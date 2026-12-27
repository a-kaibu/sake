//! ハンドルのファイルの種類 (`file_type`) の性質。Windows 実機との照合は guest/fileinfo.c の縦断試験。

use crate::seek::FILE_TYPE_CHAR;
use crate::seek::FILE_TYPE_PIPE;
use sake::win::kernel32::seek::Kernel32Case;
use sake::win::kernel32::seek::Object;
use crate::seek::file_type;
use sake::win::handles::ThreadRef;
use sake::host::Stream;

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
