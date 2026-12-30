//! 名前の長さの規則の性質。Windows 実機との照合は guest/attrlong.c。

use super::absent_device;
use super::joined_fits;

/// 任意の長さの組で、収まるのは足した長さが 259 単位以下のときだけで、長くすると収まらない方へしか変わらないこと。
#[kani::proof]
#[kani::unwind(1)]
fn path_joined_fits() {
    let (rest, place): (usize, usize) = (kani::any(), kani::any());
    let rooted: bool = kani::any();
    let whole = if rooted { rest.checked_add(2) } else { rest.checked_add(place).and_then(|sum| sum.checked_add(3)) };
    assert_eq!(joined_fits(rest, rooted, place), whole.is_some_and(|whole| whole <= 259));
    if rest < usize::MAX && joined_fits(rest + 1, rooted, place) {
        assert!(joined_fits(rest, rooted, place));
    }
}

/// 無いと測ったデバイスは、区切り二つと `.` と区切りの後の名前で決まる (区切りは `\` か `/`、大文字と小文字は区別しない)。
/// 9 バイトまでの全ての名前。
#[kani::proof]
#[kani::unwind(16)]
fn absent_device_names() {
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
