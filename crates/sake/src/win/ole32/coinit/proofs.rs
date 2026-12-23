//! COM の初期化の種類と回数の進め方 (`init_step`・`release_step`・`apartment_of`) と OleUninitialize の決め方 (`ole_release`) の、回数の全ての値についての性質。答えと最後のエラーの Windows
//! 実機との照合は guest/oleinit.c の縦断試験。

use super::{Apartment, Entered, InitStep, OleRelease, apartment_of, init_step, ole_release, release_step};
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

/// 測った旗だけを種類にし、COINIT_APARTMENTTHREADED の印のあるときだけ一本。
#[kani::proof]
#[kani::unwind(1)]
fn apartment_rules() {
    let flags: u32 = kani::any();
    match apartment_of(flags) {
        Some(Apartment::Single) => assert!(flags & 2 != 0 && flags & !6 == 0),
        Some(Apartment::Multi) => assert_eq!(flags, 0),
        None => assert!(flags != 0 && flags != 2 && flags != 6),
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
