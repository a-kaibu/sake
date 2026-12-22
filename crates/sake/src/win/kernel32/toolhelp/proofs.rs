//! プロセスの一覧の写しの、旗・大きさとハンドルの確かめ・位置の進め方の証明。

use super::{Checked, SnapshotKey, checked, process_snapshot, step};
use crate::win::error::WinError;

/// 写しを作る旗は TH32CS_SNAPPROCESS と、それに TH32CS_INHERIT を足したものの二つだけ。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn toolhelp_flags() {
    let flags: u32 = kani::any();
    assert_eq!(process_snapshot(flags), flags == 2 || flags == 0x8000_0002);
}

/// 読むのは 296 以上の大きさと写しが揃ったときだけで、渡した写しを読む。片方だけの誤りはそのエラー。任意の大きさと鍵。
#[kani::proof]
#[kani::unwind(1)]
fn toolhelp_entry_checks() {
    let size: u32 = kani::any();
    let key = if kani::any() { Some(SnapshotKey(kani::any())) } else { None };
    match checked(size, key) {
        Checked::Read(read) => assert!(size >= 296 && key == Some(read)),
        Checked::Fail(error) => {
            assert!((size < 296) != key.is_none());
            assert_eq!(error, if size < 296 { WinError::BAD_LENGTH } else { WinError::INVALID_HANDLE });
        }
        Checked::Unmeasured => assert!(size < 296 && key.is_none()),
    }
}

/// 位置は写しの中だけを答え、答えたら一つ進み、終わりで動かない。Process32First は前の位置に依らない。任意の数と位置。
#[kani::proof]
#[kani::unwind(1)]
fn toolhelp_positions() {
    let count: usize = kani::any();
    let next: usize = kani::any();
    let first: bool = kani::any();
    let stepped = step(count, next, first);
    let at = if first { 0 } else { next };
    match stepped.shown {
        Some(shown) => assert!(shown == at && shown < count && stepped.next == shown + 1),
        None => assert!(at >= count && stepped.next == at),
    }
    if first {
        assert_eq!(stepped, step(count, kani::any(), true));
    }
}
