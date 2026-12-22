//! GIF の読み方の試験。

use crate::file::tests::matched;
use crate::{Fault, File, Unread};

#[test]
fn animations_match_the_measured_rules() {
    assert_eq!(matched(&["gif-"]), 12);
}

#[test]
fn broken_animations_answer_as_windows() {
    assert_eq!(matched(&["broken-gif", "broken-big-gif", "cut-gif"]), 99);
}

/// 読み進められない区画は、初めの絵より前ならファイルの答えに、後ならそこまでの絵になる (guest/wickinds.golden)。
#[test]
fn files_stop_at_broken_sections() {
    let head = b"GIF89a\x01\0\x01\0\xf0\x01\x02\x01\x02\x03\x04\x05\x06".as_slice();
    let shot = b",\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0".as_slice();
    let read = |parts: &[&[u8]]| File::read(&[&[head], parts].concat().concat()).map(|file| file.pictures.len());
    // 途中で切れた区画は、ファイルの終わりに置く。
    let cut: [&[u8]; 3] = [b"!\xfe\x05ab", b"!\xf9\x04\x01", b"!\xff\x0bNETS"];
    for part in cut {
        assert_eq!(read(&[part]), Err(Unread::Fault(Fault::Argument)), "{part:?}");
        assert_eq!(read(&[shot, part]), Ok(1), "{part:?}");
    }
    let whole: [(&[u8], Fault); 4] = [
        (b";", Fault::Nothing),
        (b"\x07", Fault::Nothing),
        (b"!\xff\x0bNETSCAPE2.0\0", Fault::Argument),
        (b"!\xf9\x04\0\0\0\0\x02ab\0", Fault::Nothing),
    ];
    for (part, fault) in whole {
        assert_eq!(read(&[part, shot, b";"]), Err(Unread::Fault(fault)), "{part:?}");
        assert_eq!(read(&[shot, part, shot, b";"]), Ok(1), "{part:?}");
    }
    assert_eq!(read(&[b"\0\0\0", shot, b"\0", shot]), Ok(2));
}
