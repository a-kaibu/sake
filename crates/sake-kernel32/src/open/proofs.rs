//! 無いと測ったデバイスの名前 (`absent_device`) と、開けない訳の最後のエラーの性質。開いた答えと Windows 実機との照合は guest/sysmisc.c の
//! hint.*・guest/devopen.c・guest/widefiles.c の縦断試験。

use crate::open::obstacle_error;
use sake::svc::files::Obstacle;
use sake::win::error::WinError;
use crate::path::absent_device;

/// 無いと測ったデバイスは、区切り二つと `.` と区切りの後の名前で決まる (区切りは `\` か `/`、大文字と小文字は区別しない)。
/// 9 バイトまでの全ての名前。
#[kani::proof]
#[kani::unwind(16)]
fn absent_device_names() {
    use crate::path::absent_device;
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

/// 開けない訳の最後のエラー。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_obstacles() {
    assert!(obstacle_error(Obstacle::Sharing) == WinError::SHARING_VIOLATION);
    assert!(obstacle_error(Obstacle::Vanishing) == WinError::ACCESS_DENIED);
}
