//! 権限と旗の性質。

use crate::open::sought;
use crate::store::{PAGE, split};
use crate::{Identity, Refusal, Whence};
use crate::tree::granted;

/// 持ち主はグループの権限を、グループは残りの権限を借りられない。
#[kani::proof]
#[kani::unwind(1)]
fn the_first_class_that_fits_decides() {
    let mode: u16 = kani::any();
    let owner = Identity { user: kani::any(), group: kani::any() };
    let who = Identity { user: kani::any(), group: kani::any() };
    let given = granted(mode, owner, who);
    assert!(given <= 7);
    let shift = match (owner.user == who.user, owner.group == who.group) {
        (true, _) => 6,
        (false, true) => 3,
        (false, false) => 0,
    };
    assert!(given == (mode >> shift) & 7);
}

/// `lseek` は負の位置を答えず、桁あふれで位置を取り違えない。
#[kani::proof]
#[kani::unwind(1)]
fn a_sought_place_is_never_negative() {
    let (from, size, offset): (i64, i64, i64) = (kani::any(), kani::any(), kani::any());
    let hole: Option<i64> = kani::any();
    let whence = match kani::any::<u8>() % 5 {
        0 => Whence::Start,
        1 => Whence::Current,
        2 => Whence::End,
        3 => Whence::Hole,
        _ => Whence::Data,
    };
    kani::assume(size >= 0 && hole.is_none_or(|hole| hole >= 0));
    let base = match whence {
        Whence::Current => i128::from(from),
        Whence::End => i128::from(size),
        Whence::Start | Whence::Hole | Whence::Data => 0,
    };
    let exact = base + i128::from(offset);
    match sought(from, size, hole, offset, whence) {
        Ok(to) => {
            assert!(to >= 0);
            assert!(whence == Whence::Hole && Some(to) == hole || i128::from(to) == exact);
        }
        Err(Refusal::Overflow) => assert!(i64::try_from(exact).is_err()),
        Err(Refusal::Invalid) => assert!(exact < 0),
        Err(refusal) => assert!(refusal == Refusal::NothingThere && matches!(whence, Whence::Hole | Whence::Data)),
    }
}

/// 位置は、塊の番号と塊の中の場所に一通りに分かれる。
#[kani::proof]
#[kani::unwind(9)]
fn a_position_is_a_page_and_a_place_in_it() {
    let at: u64 = kani::any();
    let (page, place) = split(at);
    let place = u64::try_from(place).unwrap();
    assert!(place < PAGE && page * PAGE + place == at);
}
