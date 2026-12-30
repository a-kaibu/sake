//! COM の初期化の種類と回数の進め方 (`init_step`・`release_step`) と OleUninitialize の決め方 (`ole_release`) の、回数の全ての値についての性質。答えと最後のエラーの Windows
//! 実機との照合は guest/oleinit.c の縦断試験。

use super::{Apartment, Counts, Entered, InitStep, OleRelease, init_step, ole_release, release_step};
use crate::cases::Ole32Case;

/// OLE の回数があれば解放し、どちらも 0 なら何もせず、OLE が 0 で COM だけ初期化していれば測っていないとして止める。
#[kani::proof]
#[kani::unwind(1)]
fn ole_release_rule() {
    let (ole, co): (u32, u32) = (kani::any(), kani::any());
    match ole_release(Counts { ole, com: co }) {
        Ok(OleRelease::Release) => assert!(ole != 0),
        Ok(OleRelease::Nothing) => assert!(ole == 0 && co == 0),
        Err(Ole32Case::OleUninitializeWithoutOle) => assert!(ole == 0 && co != 0),
        Err(_) => panic!("他の拒み方"),
    }
}

/// 任意の種類。
fn any_apartment() -> Apartment {
    if kani::any() { Apartment::Single } else { Apartment::Multi }
}

/// 任意の初期化してある状態。
fn any_entered() -> Entered {
    Entered { apartment: any_apartment(), count: kani::any() }
}

/// 初めては頼んだ種類で回数 1、同じ種類は種類を保って一つ足し、違う種類は変えず、尽きた回数は止める。
#[kani::proof]
#[kani::unwind(1)]
fn init_step_rule() {
    let wanted = any_apartment();
    let now = if kani::any() { Some(any_entered()) } else { None };
    match (now, init_step(now, wanted)) {
        (None, InitStep::First(made)) => assert!(made.apartment == wanted && made.count.get() == 1),
        (Some(old), InitStep::Again(new)) => assert!(old.apartment == wanted && new.apartment == wanted && new.count.get() == old.count.get() + 1),
        (Some(old), InitStep::Changed) => assert!(old.apartment != wanted),
        (Some(old), InitStep::Exhausted) => assert!(old.apartment == wanted && old.count.get() == u32::MAX),
        _ => panic!("他の答え"),
    }
}

/// 解放は種類を保って一つ減らし、最後の一回だけ忘れる。初期化の逆になる。
#[kani::proof]
#[kani::unwind(1)]
fn release_step_rule() {
    let now = any_entered();
    match release_step(now) {
        Some(left) => {
            assert!(left.apartment == now.apartment && left.count.get() == now.count.get() - 1);
            assert_eq!(init_step(Some(left), left.apartment), InitStep::Again(now));
        }
        None => assert_eq!(now.count.get(), 1),
    }
}
