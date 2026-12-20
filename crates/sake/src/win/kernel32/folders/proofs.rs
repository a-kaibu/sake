//! GetSystemDirectoryA などの書く・返す長さの決め方 (`directory_answer`) と GetDriveTypeA の名前の形の分け方
//! (`drive_root`) の全ての入力についての性質。ゲストのメモリの読み書きと Windows 実機との照合は guest/windir.c・
//! guest/trialmisc.c の縦断試験。

use super::{Root, directory_answer, drive_root};

#[kani::proof]
#[kani::unwind(1)]
fn directory_name_answer() {
    let (length, size): (u32, u32) = (kani::any(), kani::any());
    let (writes, returned) = directory_answer(length, size);
    // 終端の 0 まで入るときだけ書き、書いたら名前の長さ、書かなければ要る大きさ (終端込み) を返す。
    assert_eq!(writes, length < size);
    if writes {
        assert_eq!(returned, length);
    } else {
        assert_eq!(returned, length.saturating_add(1));
        assert!(returned >= size || length == u32::MAX);
    }
}

fn separator(byte: u8) -> bool {
    byte == b'\\' || byte == b'/'
}

#[kani::proof]
#[kani::unwind(5)]
fn drive_root_forms() {
    let bytes: [u8; 4] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= bytes.len());
    let text = &bytes[..length];
    let lettered = length >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    let c_drive = lettered && bytes[0].eq_ignore_ascii_case(&b'C');
    let root_only = lettered && (length == 2 || (length == 3 && separator(bytes[2])));
    match drive_root(text) {
        Root::Empty => assert_eq!(length, 0),
        Root::Fixed => assert!((length == 1 && separator(bytes[0])) || (root_only && c_drive)),
        Root::OtherDrive => assert!(root_only && !c_drive),
        Root::UnderC => assert!(c_drive && length >= 4 && separator(bytes[2])),
        Root::Unmeasured => {
            assert!(length >= 1);
            assert!(!(length == 1 && separator(bytes[0])));
            assert!(!root_only);
            assert!(!(c_drive && separator(bytes[2])));
        }
    }
}
