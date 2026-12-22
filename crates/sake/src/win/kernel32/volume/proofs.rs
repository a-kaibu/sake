//! sake の機械の C: の値の関係 (Windows で測った関係を満たすこと) と、ドライブの名前の形。Windows との照合は
//! guest/fileattr.c の縦断試験。

use super::{Form, VOLUME, c_root, drive_strings_answer, missing_directory, other_drive};
use crate::win::error::WinError;

/// 空き ≤ 全体、セクタとクラスタの大きさは 2 の冪、バイトの値は u64 に収まり、クラスタの数から決まる。どのクラスタの数でも溢れない。
#[kani::proof]
#[kani::unwind(1)]
fn volume_values_are_consistent() {
    assert!(VOLUME.free_clusters <= VOLUME.clusters);
    assert!(VOLUME.bytes_per_sector.is_power_of_two() && VOLUME.sectors_per_cluster.is_power_of_two());
    let clusters: u32 = kani::any();
    let bytes = VOLUME.bytes(clusters);
    // VOLUME のクラスタの大きさ (4096 バイト) では 32 ビットのどの数でも溢れない。
    assert_eq!(u128::from(bytes), u128::from(clusters) * u128::from(VOLUME.sectors_per_cluster) * u128::from(VOLUME.bytes_per_sector));
    assert!(VOLUME.bytes(VOLUME.free_clusters) <= VOLUME.bytes(VOLUME.clusters));
    assert_eq!(missing_directory(Form::Clusters), WinError::FILE_NOT_FOUND);
    assert_eq!(missing_directory(Form::Bytes), WinError::PATH_NOT_FOUND);
}

/// C: の根と C: でないドライブは重ならず、3 バイトまでの全ての名前で形の通りに分かれる。
#[kani::proof]
#[kani::unwind(5)]
fn drive_names() {
    let bytes: [u8; 3] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 3);
    let name = &bytes[..len];
    assert!(!(c_root(name) && other_drive(name)));
    if c_root(name) {
        assert!(len == 3 && (bytes[0] == b'C' || bytes[0] == b'c') && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/'));
    }
    if other_drive(name) {
        assert!(len >= 2 && bytes[0].is_ascii_alphabetic() && bytes[0] != b'C' && bytes[0] != b'c' && bytes[1] == b':');
    }
    assert!(c_root(b"C:\\") && c_root(b"c:/") && !c_root(b"C:") && other_drive(b"Q:\\") && !other_drive(b"C:\\") && !other_drive(b"\\"));
}

/// GetLogicalDriveStringsA は、後ろの 0 まで入る根だけを書き、全て書くときだけ並びの長さを返す。機械の持てる 26 個までの
/// ドライブと任意の大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn drive_strings_answers() {
    let (count, size): (u32, u32) = (kani::any(), kani::any());
    kani::assume(count <= 26);
    let (written, returned) = drive_strings_answer(count, size);
    assert!(written <= count);
    assert!(written == 0 || written * 4 + 1 <= size);
    assert!(written == count || (written + 1) * 4 + 1 > size);
    assert_eq!(returned, if written == count { count * 4 } else { count * 4 + 1 });
}
