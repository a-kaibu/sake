//! 完全な名前の見分けと、GetModuleHandleExW の旗の試験。

use super::ex::{ExRequest, Sought, ex_request};
use super::settled_path;
use crate::modules::Counting;

#[test]
fn settled_paths_name_one_file() {
    for name in ["C:\\a.dll", "c:\\dir\\a", "C:\\dir.x\\a.", "C:\\Windowsx\\a.dll"] {
        assert!(settled_path(name), "{name}");
    }
    for name in ["a.dll", "dir\\a.dll", "C:", "C:\\", "C:\\dir\\", "D:\\a.dll", "C:\\dir/a.dll", "C:\\.\\a.dll", "C:\\..\\a.dll", "C:\\\\a.dll", "C:\\dir.\\a.dll", "C:\\dir \\a.dll", "C:\\..", "C:\\WINDOWS\\a.dll", "\\\\?\\C:\\a.dll"] {
        assert!(!settled_path(name), "{name}");
    }
}

#[test]
fn flags_choose_what_to_find_and_how_to_count() {
    let address = 0x0040_1000;
    assert_eq!(ex_request(6, address), ExRequest::Find(Sought::Address, Counting::Unchanged));
    assert_eq!(ex_request(5, address), ExRequest::Find(Sought::Address, Counting::Pinned));
    assert_eq!(ex_request(0, address), ExRequest::Find(Sought::Name, Counting::Added));
    assert_eq!(ex_request(2, 0), ExRequest::Find(Sought::Exe, Counting::Unchanged));
    for (flags, name) in [(6, 0), (3, address), (7, address), (8, address)] {
        assert_eq!(ex_request(flags, name), ExRequest::Invalid);
    }
    for flags in [9, u32::MAX] {
        assert_eq!(ex_request(flags, address), ExRequest::Unmeasured);
    }
}
