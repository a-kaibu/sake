//! 手順の積み重ねの性質。Windows 実機との照合は guest/varhold.c・guest/saown.c の縦断試験。

use super::{Called, Op, Errand};

/// 積んだ手順は前から順に、元の残りより先に進む。任意のオブジェクトの三つの手順。
#[kani::proof]
#[kani::unwind(4)]
fn oleaut_work_order() {
    let (first, second, rest): (u32, u32, u32) = kani::any();
    let mut work = Errand::new(Called::VariantCopy);
    work.next(&[Op::Keep(rest)]);
    work.next(&[Op::Release(first), Op::Keep(second)]);
    assert_eq!(work.ops.pop(), Some(Op::Release(first)));
    assert_eq!(work.ops.pop(), Some(Op::Keep(second)));
    assert_eq!(work.ops.pop(), Some(Op::Keep(rest)));
    assert_eq!(work.ops.pop(), None);
}

/// 失敗の後に残るのは、錠を外すことと作りかけの配列を放すことだけで、もう一度失敗しても同じものが残る。任意の番地。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_work_failure() {
    let (array, out): (u32, u32) = kani::any();
    let discard = Some(Op::Discard { array, out });
    assert_eq!(Op::Made { array, out }.on_failure(), discard);
    assert_eq!(Op::Discard { array, out }.on_failure(), discard);
    assert_eq!(Op::Unlock(array).on_failure(), Some(Op::Unlock(array)));
    assert_eq!(Op::Keep(array).on_failure(), None);
    assert_eq!(Op::Release(array).on_failure(), None);
    assert_eq!(Op::Word { at: out, word: array }.on_failure(), None);
}
