//! スレッドの情報の欄 (`Slot`) の性質。Windows 実機との照合は guest/errinfo.c・guest/errgive.c の縦断試験。

use super::Slot;

/// 任意の情報で、入れ替えは前の情報を返して新しい情報を持ち、手放すのは渡した情報をまだ持っているときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn ole_error_slot() {
    let (held, new, given): (u32, u32, u32) = kani::any();
    let mut slot = Slot { held };
    assert_eq!(slot.replace(new), held);
    assert_eq!(slot.held, new);
    let whole = slot.give(given);
    assert_eq!(whole, new == given);
    assert_eq!(slot.held, if whole { 0 } else { new });
}
