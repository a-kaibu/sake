//! 覚えて答える設定の値の決まりの証明。Windows 実機との照合は guest/procthr.c の縦断試験。

use super::{AWAY_MODE, CONTINUOUS, EXECUTION_STATES, Habits, GUARANTEE_MARGIN, NO_ALIGNMENT_FAULT, Settings, combined, granted, Held};
use crate::win::error::WinError;
use crate::win::PAGE;

/// 全ての前の値と渡した値で、新しいエラーモードは渡したビットを全て含み、他に加わるのは降りないビットだけ。二度目の同じ値では変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn process_error_modes() {
    let before: u32 = kani::any();
    let asked: u32 = kani::any();
    let after = combined(before, asked);
    assert!(after & asked == asked);
    assert!(after & !asked == before & !asked & NO_ALIGNMENT_FAULT);
    assert!(combined(after, asked) == after);
}

/// 作るスレッドはプロセスの優先度の上げ方だけを受け継ぐ。
#[kani::proof]
#[kani::unwind(1)]
fn thread_settings() {
    let settings = Settings { error_mode: kani::any(), boost_disabled: kani::any(), ..Settings::START };
    let mut habits = settings.habits();
    assert!(habits.boost_disabled == settings.boost_disabled);
    habits.set_boost_disabled(false);
    assert!(habits == Habits::START);
}

/// 知っているビットだけで、AWAY_MODE なら CONTINUOUS も含む要求。
fn accepted(asked: u32) -> bool {
    asked & !EXECUTION_STATES == 0 && (asked & AWAY_MODE == 0 || asked & CONTINUOUS != 0)
}

/// 全ての要求の並び (二つ) で、覚えた要求は [`CONTINUOUS`] を含む最後の正しいもので、断った要求は何も変えない。
#[kani::proof]
#[kani::unwind(1)]
fn execution_states() {
    let mut habits = Habits::START;
    let first: u32 = kani::any();
    let second: u32 = kani::any();
    let valid = accepted(first);
    assert!(habits.request(first) == valid.then_some(CONTINUOUS));
    let kept = if valid && first & CONTINUOUS != 0 { first } else { CONTINUOUS };
    assert!(habits.execution == kept);
    assert!(habits.request(second) == accepted(second).then_some(kept));
    assert!(habits.execution & CONTINUOUS != 0);
}

/// 全ての権利の組で、求める権利のどれかを持つハンドルだけが使え、持たなければ ERROR_ACCESS_DENIED。
#[kani::proof]
#[kani::unwind(1)]
fn handle_rights() {
    let access: u32 = kani::any();
    let right: u32 = kani::any();
    let shift: u32 = kani::any();
    kani::assume(shift < 32);
    let result = granted(Held(access), right);
    if (access >> shift) & (right >> shift) & 1 == 1 {
        assert!(result == Ok(()));
    }
    assert!(result == Ok(()) || result == Err(WinError::ACCESS_DENIED));
    assert!(granted(Held(access), 0).is_err());
}

/// 全ての大きさで、保証はページの倍数のままで減らず、受け入れたら `asked` 以上でスタックより小さい。
#[kani::proof]
#[kani::unwind(1)]
fn stack_guarantees() {
    let pages: u32 = kani::any();
    kani::assume(pages < 0x1000);
    let room: u32 = kani::any();
    let asked: u32 = kani::any();
    let before = pages * PAGE;
    let mut habits = Habits { guarantee: before, ..Habits::START };
    let accepted = habits.guarantee(asked, room);
    assert!(habits.guarantee % PAGE == 0 && habits.guarantee >= before);
    if accepted {
        assert!(habits.guarantee >= asked && (habits.guarantee == before || (habits.guarantee < room - GUARANTEE_MARGIN && habits.guarantee - asked < PAGE)));
    } else {
        assert!(habits.guarantee == before);
    }
}
