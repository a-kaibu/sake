//! sake の機械の C: の値の関係 (Windows で測った関係を満たすこと) と、ドライブの名前の形。Windows との照合は
//! guest/fileattr.c・guest/trialmisc.c・guest/volinfo.c の縦断試験。

use super::{DRIVES, Form, Root, VOLUME, c_root, drive_mask, drive_root, drive_strings_answer, missing_directory, other_drive};
use crate::win::kernel32::path::{COLON, drive_letter, separator};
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

/// ASCII の英字の単位の大文字。
///
/// # 契約
/// - 後: 英字ならその大文字、他は `None`
fn letter(unit: u16) -> Option<u8> {
    match unit {
        0x41..=0x5A | 0x61..=0x7A => Some((unit & 0xDF) as u8),
        _ => None,
    }
}

/// C: の根と C: でないドライブは重ならず、3 単位までの全ての名前で形の通りに分かれる。
#[kani::proof]
#[kani::unwind(5)]
fn drive_names() {
    let units: [u16; 3] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 3);
    let name = &units[..len];
    let lettered = len >= 2 && units[1] == COLON;
    let drive = if lettered { letter(units[0]) } else { None };
    assert_eq!(drive_letter(name).map(|found| found.to_ascii_uppercase()), drive);
    assert_eq!(c_root(name), len == 3 && drive == Some(b'C') && separator(units[2]));
    assert_eq!(other_drive(name), drive.is_some_and(|found| found != b'C'));
}

/// GetDriveType の名前の形は、4 単位までの全ての名前で一通りに決まる。
#[kani::proof]
#[kani::unwind(5)]
fn drive_root_forms() {
    let units: [u16; 4] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= units.len());
    let text = &units[..length];
    let lettered = length >= 2 && letter(units[0]).is_some() && units[1] == COLON;
    let c_drive = lettered && letter(units[0]) == Some(b'C');
    let root_only = lettered && (length == 2 || (length == 3 && separator(units[2])));
    match drive_root(text) {
        Root::Empty => assert_eq!(length, 0),
        Root::Fixed => assert!((length == 1 && separator(units[0])) || (root_only && c_drive)),
        Root::OtherDrive => assert!(root_only && !c_drive),
        Root::UnderC => assert!(c_drive && length >= 4 && separator(units[2])),
        Root::Unmeasured => {
            assert!(length >= 1);
            assert!(!(length == 1 && separator(units[0])));
            assert!(!root_only);
            assert!(!(c_drive && separator(units[2])));
        }
    }
}

/// ドライブの文字のビットは、立てた英大文字だけのビット。
#[kani::proof]
#[kani::unwind(4)]
fn drive_masks() {
    let letters: [u8; 2] = kani::any();
    let mask = drive_mask(&letters);
    let bit: u32 = kani::any();
    kani::assume(bit < 32);
    let held = letters.iter().any(|letter| letter.is_ascii_uppercase() && u32::from(letter - b'A') == bit);
    assert_eq!(mask >> bit & 1 == 1, held);
    assert_eq!(drive_mask(&DRIVES), 4);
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
