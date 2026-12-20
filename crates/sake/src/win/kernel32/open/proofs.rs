//! CreateFile の扱う属性と旗 (`plain_attributes`) と、無いと測ったデバイスの名前 (`absent_device`) の性質。開いた答えと Windows 実機との照合は guest/sysmisc.c の
//! hint.*・guest/devopen.c・guest/widefiles.c の縦断試験。

use super::plain_attributes;

/// 扱うのは 0 と、FILE_ATTRIBUTE_NORMAL・FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS だけを組み合わせた旗。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_hint_flags() {
    let flags: u32 = kani::any();
    assert_eq!(plain_attributes(flags), flags & !(0x80 | 0x20 | 0x100 | 0x0800_0000 | 0x1000_0000) == 0);
    assert!(plain_attributes(0) && plain_attributes(0x80) && plain_attributes(0x0800_0000) && plain_attributes(0x120) && plain_attributes(0x180));
    assert!(!plain_attributes(0x4000_0000) && !plain_attributes(0x2));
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

/// 前に無かったファイルと、CREATE_ALWAYS (2) で開いたファイルだけが、渡した属性を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_replaces_attributes() {
    let existed: bool = kani::any();
    let how: u32 = kani::any();
    assert_eq!(super::replaces_attributes(existed, how), !existed || how == 2);
}
