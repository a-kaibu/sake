//! CreateFile の扱う属性と旗 (`plain_attributes`) と、無いと測ったデバイスの名前 (`absent_device`) の性質。開いた答えと Windows 実機との照合は guest/sysmisc.c の
//! hint.*・guest/devopen.c・guest/widefiles.c の縦断試験。

use super::{plain_attributes, rights};
use crate::svc::attributes::{Attributes, Marks};

/// 扱うのは 0 と、測った属性・FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS・FILE_FLAG_WRITE_THROUGH だけを組み合わせた旗。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_hint_flags() {
    let flags: u32 = kani::any();
    assert_eq!(plain_attributes(flags), flags & !(0x39F7 | 0x0800_0000 | 0x1000_0000 | 0x4000_0000 | 0x8000_0000) == 0);
    assert!(plain_attributes(0) && plain_attributes(0x80) && plain_attributes(0x0800_0000) && plain_attributes(0x120) && plain_attributes(0x180) && plain_attributes(0x7) && plain_attributes(0x8000_0080) && plain_attributes(0x4000_0080));
    assert!(!plain_attributes(0x4000) && !plain_attributes(0x8) && !plain_attributes(0x200) && !plain_attributes(0x400));
}

/// 無いと測ったデバイスは、区切り二つと `.` と区切りの後の名前で決まる (区切りは `\` か `/`、大文字と小文字は区別しない)。
/// 9 バイトまでの全ての名前。
#[kani::proof]
#[kani::unwind(16)]
fn absent_device_names() {
    use crate::win::kernel32::path::absent_device;
    let bytes: [u8; 9] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 9);
    let name = &bytes[..len];
    if absent_device(name) {
        assert!(len >= 7);
        assert!(matches!(bytes[0], b'\\' | b'/') && matches!(bytes[1], b'\\' | b'/') && bytes[2] == b'.' && matches!(bytes[3], b'\\' | b'/'));
        let upper = |at: usize| bytes[at].to_ascii_uppercase();
        assert!(
            (len == 7 && upper(4) == b'T' && upper(5) == b'R' && upper(6) == b'W')
                || (len == 8 && upper(4) == b'S' && upper(5) == b'I' && upper(6) == b'C' && upper(7) == b'E')
                || (len == 9 && upper(4) == b'N' && upper(5) == b'T')
        );
    }
    assert!(absent_device(b"\\\\.\\SICE") && absent_device(b"//./sice") && absent_device(b"\\\\.\\NTICE") && absent_device(b"\\\\.\\trw"));
    assert!(!absent_device(b"\\\\.\\SIC") && !absent_device(b"\\\\?\\SICE") && !absent_device(b"C:\\SICE"));
}

/// 前に無かったファイルは渡した属性で作った印、CREATE_ALWAYS (2) で開いたファイルは前の印に足した印、TRUNCATE_EXISTING (5) は
/// 前の印に ARCHIVE を足した印になり、他は変えない。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_replaces_attributes() {
    let existed: bool = kani::any();
    let how: u32 = kani::any();
    let flags: u32 = kani::any();
    let bits: u32 = kani::any();
    let before = Attributes::set(bits);
    let after = super::marks_after(Some(Marks::File(before)), existed, how, flags);
    if !existed {
        assert_eq!(after, Some(Attributes::created(flags)));
    } else if how == 2 {
        assert_eq!(after, Some(before.recreated(flags)));
    } else if how == 5 {
        assert_eq!(after, Some(before.archived()));
    } else {
        assert_eq!(after, None);
    }
    if existed && how == 2 {
        assert_eq!(super::marks_after(None, true, 2, flags), Some(Attributes::FRESH_FILE.recreated(flags)));
    }
}

/// 属性で拒むのは、CREATE_NEW (1) の他で開き、覚えた印が READONLY で書くか置き換えるとき、HIDDEN・SYSTEM を渡さずに CREATE_ALWAYS で開くときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_refuses_marked_files() {
    let bits: u32 = kani::any();
    let write: bool = kani::any();
    let how: u32 = kani::any();
    let flags: u32 = kani::any();
    let marks = Attributes::set(bits);
    let readonly = bits & 1 != 0;
    let hidden_missing = bits & 6 & !flags != 0;
    let expected = (how != 1 && readonly && (write || how == 2 || how == 5)) || (how == 2 && hidden_missing);
    assert_eq!(super::refused(Some(Marks::File(marks)), write, how, flags), expected);
    assert!(!super::refused(None, write, how, flags));
    assert!(!super::refused(Some(Marks::Directory(marks)), write, how, flags));
}

/// 受け取る権利は 0x120089 (読むだけ)・0x120116 (書くだけ)・0x12019F (両方) と、GENERIC_READ・GENERIC_WRITE の 0 でない組だけ。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_rights() {
    let access: u32 = kani::any();
    let expected = match access {
        0x0012_0089 | 0x8000_0000 => Some((true, false)),
        0x0012_0116 | 0x4000_0000 => Some((false, true)),
        0xC000_0000 | 0x0012_019F => Some((true, true)),
        _ => None,
    };
    assert_eq!(rights(access), expected);
}
