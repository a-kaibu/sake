//! CoInitialize・OleInitialize の回数の進め方 (`init_step`) と OleUninitialize の決め方 (`ole_release`) の、回数の全ての値についての性質。答えと最後のエラーの Windows
//! 実機との照合は guest/oleinit.c の縦断試験。

use super::{OleRelease, S_FALSE, S_OK, init_step, ole_release};
use crate::win::cases::Ole32Case;

/// OLE の回数があれば解放し、どちらも 0 なら何もせず、OLE が 0 で COM だけ初期化していれば測っていないとして止める。
#[kani::proof]
#[kani::unwind(1)]
fn ole_release_rule() {
    let (ole, co): (u32, u32) = (kani::any(), kani::any());
    match ole_release(ole, co) {
        Ok(OleRelease::Release) => assert!(ole != 0),
        Ok(OleRelease::Nothing) => assert!(ole == 0 && co == 0),
        Err(Ole32Case::OleUninitializeWithoutOle) => assert!(ole == 0 && co != 0),
        Err(_) => panic!("他の拒み方"),
    }
}

/// COM の初期化は回数を一つ足し、初めてだけ S_OK で他は S_FALSE。尽きた回数は止める。
#[kani::proof]
#[kani::unwind(1)]
fn init_step_rule() {
    let count: u32 = kani::any();
    match init_step(count) {
        Some((next, answer)) => {
            assert_eq!(next, count + 1);
            assert_eq!(answer, if count == 0 { S_OK } else { S_FALSE });
        }
        None => assert_eq!(count, u32::MAX),
    }
}

/// 任意の通し番号の GUID は、版 4 と RFC 4122 の変種。
#[kani::proof]
#[kani::unwind(9)]
fn ole_guid_version() {
    let bytes = super::guid(kani::any());
    assert_eq!(bytes[7] >> 4, 4);
    assert_eq!(bytes[8] >> 6, 2);
}
