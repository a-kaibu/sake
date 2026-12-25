//! SHGetFileInfoA の呼び出しの種類の Kani の検証。

use super::{Request, request};

/// ディレクトリの属性の、SHGFI_ICONLOCATION を持つ測った四つの旗だけを受ける。番号は空の名前なら -1033、他は -3。
#[kani::proof]
#[kani::unwind(1)]
fn shell_file_info_request() {
    let attributes: u32 = kani::any();
    let flags: u32 = kani::any();
    let empty: bool = kani::any();
    let located = flags == 0x1010 || !empty && (flags == 0x1011 || flags == 0x1012);
    match request(attributes, flags, empty) {
        Ok(Request::Location(index)) => {
            assert!(attributes == 0x10 && located);
            assert_eq!(index.cast_unsigned(), if empty { 0xFFFF_FBF7 } else { 0xFFFF_FFFD });
        }
        Ok(Request::Existing) => assert!((attributes == 0 || attributes == 0x10) && flags == 0x1000 && !empty),
        Err(_) => assert!((attributes != 0x10 || !located) && (attributes != 0 && attributes != 0x10 || flags != 0x1000 || empty)),
    }
}
