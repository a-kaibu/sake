//! CreateFile の扱う属性と旗 (`plain_attributes`) と、無いと測ったデバイスの名前 (`absent_device`) の性質。開いた答えと Windows 実機との照合は guest/sysmisc.c の
//! hint.*・guest/devopen.c・guest/widefiles.c の縦断試験。

use super::{obstacle_error, plain_attributes, rights, undeletable};
use crate::svc::attributes::{Attributes, Marks};
use crate::svc::files::Obstacle;
use crate::win::args::AccessMask;
use crate::win::error::WinError;

/// 扱うのは 0 と、測った属性・FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS・FILE_FLAG_WRITE_THROUGH・FILE_FLAG_OVERLAPPED・FILE_FLAG_DELETE_ON_CLOSE・FILE_FLAG_BACKUP_SEMANTICS・FILE_FLAG_OPEN_REPARSE_POINT だけを組み合わせた旗。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_hint_flags() {
    let flags: u32 = kani::any();
    assert_eq!(plain_attributes(flags), flags & !(0x39F7 | 0x0800_0000 | 0x1000_0000 | 0x4000_0000 | 0x8000_0000 | 0x0400_0000 | 0x0200_0000 | 0x0020_0000) == 0);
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

/// 受け取る権利は、測った権利だけを組み合わせ、追記の権利に書く権利が付くもの。閉じると消えるなら、いつも消す権利を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_rights() {
    let access: u32 = kani::any();
    let vanishes: bool = kani::any();
    let has = |bits: u32| access & bits != 0;
    let all = has(0x1000_0000);
    let write = all || has(0x4000_0000) || has(0x2);
    let given = rights(AccessMask(access), vanishes);
    assert_eq!(given.is_none(), access & !0xD01F_019F != 0 || (has(0x4) && !write));
    if let Some(given) = given {
        assert_eq!((given.read, given.write), (all || has(0x8000_0000) || has(0x1), write));
        assert_eq!((given.delete, given.attributes), (vanishes || all || has(0x1_0000), all || has(0x4000_0000) || has(0x100)));
        assert_eq!(given.security.read_control, has(0x2_0000 | 0xD000_0000));
        assert_eq!((given.security.write_dac, given.security.write_owner), (all || has(0x4_0000), all || has(0x8_0000)));
    }
}

/// 開けない訳の最後のエラー。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_obstacles() {
    assert!(obstacle_error(Obstacle::Sharing) == WinError::SHARING_VIOLATION);
    assert!(obstacle_error(Obstacle::Vanishing) == WinError::ACCESS_DENIED);
}

/// 閉じると消えるファイルを読み取り専用のために拒むのは、在る読み取り専用のファイルを CREATE_NEW (1) の他で開くか、読み取り専用の属性を
/// 渡して、無いファイルを作る (1・2・4) とき。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_vanishing_readonly() {
    let (bits, flags): (u32, u32) = (kani::any(), kani::any());
    let missing: bool = kani::any();
    let how: u32 = kani::any();
    kani::assume(1 <= how && how <= 5);
    let makes = missing && (how == 1 || how == 2 || how == 4);
    let expected = (!missing && how != 1 && bits & 1 != 0) || (makes && flags & 1 != 0);
    assert_eq!(undeletable(Some(Marks::File(Attributes::set(bits))), missing, how, flags), expected);
}
