//! 待ち合わせのハンドルの権利の、全ての求めた権利についての性質。Windows 実機との照合は guest/syncex.c の縦断試験。

use super::{Kind, Rights};
use crate::win::args::AccessMask;
use crate::win::error::WinError;

/// 新しく作ったハンドルは、求めた権利のうち種類の持つものだけを持つ。まとめた権利は写してから数える。
#[kani::proof]
#[kani::unwind(1)]
fn sync_rights_created() {
    let (kind, asked): (Kind, u32) = (kani::any(), kani::any());
    let all = if kind == Kind::Mutex { 0x1F_0001 } else { 0x1F_0003 };
    assert_eq!(kind.all(), all);
    // 名前を渡して監査の権利を求めたときだけを断る。
    let given: bool = kani::any();
    let refused = given && asked & 0x0100_0000 != 0;
    assert!(Rights::auditable(AccessMask(asked), given) == if refused { Err(WinError::PRIVILEGE_NOT_HELD) } else { Ok(()) });
    let Rights(made) = Rights::created(kind, AccessMask(asked));
    assert_eq!(made & !all, 0);
    // まとめた権利が無ければ、求めた権利そのものとの共通部分。
    if asked & 0xF200_0000 == 0 {
        assert_eq!(made, asked & all);
    }
    if asked & 0x1200_0000 != 0 {
        assert_eq!(made, all);
    }
    // 求めるビットを増やしても、与える権利は減らない。
    let more: u32 = kani::any();
    assert_eq!(made & !Rights::created(kind, AccessMask(asked | more)).0, 0);
}

/// 在るものを開くのは、写した権利が空でなく全て種類の中にあるときだけで、そのとき新しく作ったハンドルと同じ権利になる。
#[kani::proof]
#[kani::unwind(1)]
fn sync_rights_opened() {
    let (kind, asked): (Kind, u32) = (kani::any(), kani::any());
    let found: Option<Kind> = kani::any();
    match Rights::opened(kind, found, AccessMask(asked)) {
        Ok(rights) => {
            assert_eq!(found, Some(kind));
            assert!(rights == Rights::created(kind, AccessMask(asked)) && rights.0 != 0);
            assert_eq!(asked & 0x0100_0000, 0);
            assert_eq!(rights.waits().is_ok(), rights.0 & 0x10_0000 != 0);
            assert_eq!(rights.changes().is_ok(), rights.0 & 2 != 0);
        }
        Err(error) => {
            let audit = asked & 0x0100_0000 != 0;
            assert_eq!(error == WinError::PRIVILEGE_NOT_HELD, found == Some(kind) && audit);
            assert_eq!(error == WinError::INVALID_HANDLE, found != Some(kind));
            assert_eq!(error == WinError::ACCESS_DENIED, !audit && found == Some(kind));
            assert!(asked != kind.all() || found != Some(kind));
        }
    }
}
