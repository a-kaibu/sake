//! GetTempPathW の書くものと返す値 (`temp_answer`) の性質。Windows 実機との照合は guest/temppathw.c の縦断試験。

use crate::folders::wide::Shape;
use crate::folders::wide::TempText;
use crate::folders::wide::temp_answer;

/// 名前の長さの上限 (Windows のパスの単位の上限)。
const MOST: u32 = 32_767;

/// 全ての長さと大きさで、入れ物を超えて書かず、名前を書き切ったときだけ大きさより小さい値を返す。
#[kani::proof]
#[kani::unwind(1)]
fn temp_path_answers() {
    let raw = Shape { len: kani::any(), closed: kani::any() };
    let full = Shape { len: kani::any(), closed: kani::any() };
    let size: u32 = kani::any();
    kani::assume(raw.len <= MOST && full.len <= MOST);
    match temp_answer(raw, full, size) {
        Some((TempText::Ended, returned)) => assert!(returned < size && returned >= full.len && returned - full.len <= 1),
        Some((TempText::Bare, returned)) => assert!(!full.closed && full.len < size && returned > size),
        Some((TempText::Zeros, returned)) => assert!(raw.len >= size && returned > size),
        None => assert!(raw.len < size && full.len >= size),
    }
}
