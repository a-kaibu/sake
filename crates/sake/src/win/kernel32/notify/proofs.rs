//! 通知のフィルタの分け方と、置き換えたファイルの変化の性質。Windows との照合は guest/chgnotif.c・guest/chgkinds.c の縦断試験。

use super::emptied;
use crate::svc::watches::Kinds;

/// 置き換えたファイルの変化は属性と書いた時刻を必ず、大きさを前の長さが 0 でないときだけ含む。
#[kani::proof]
#[kani::unwind(1)]
fn replaced_file_kinds() {
    let before: u64 = kani::any();
    let kinds = emptied(before);
    assert!(kinds.meets(Kinds::ATTRIBUTES) && kinds.meets(Kinds::LAST_WRITE));
    assert_eq!(kinds.meets(Kinds::SIZE), before > 0);
    assert!(!kinds.meets(Kinds::FILE_NAME) && !kinds.meets(Kinds::DIR_NAME));
}
