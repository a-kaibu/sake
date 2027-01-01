//! 呼び出しの種類の性質。

use super::{Query, Request, request};

/// アイコンの在る所を答えるのは SHGFI_ICONLOCATION のときだけで、空の名前を受けるのはそのときだけ。
#[kani::proof]
fn shell_file_info_request() {
    let (attributes, flags, empty): (u32, u32, bool) = (kani::any(), kani::any(), kani::any());
    match request(Query { attributes, flags, empty }) {
        Some(Request::Location(_) | Request::Existing) => assert!(flags & 0x1000 != 0),
        Some(Request::Blank) => assert!(!empty && (flags & !0x10 == 0 || flags == 0x2010)),
        Some(Request::NoAttributes) => assert!(!empty && flags == 0x810),
        Some(Request::ExeType) => assert!(!empty && flags == 0x2000 && attributes == 0),
        Some(Request::Named(asked)) => assert!((!empty || flags == 0x800) && (asked.display || asked.kind || asked.attributes)),
        None => {}
    }
}
