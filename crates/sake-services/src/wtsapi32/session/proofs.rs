//! セッションの通知の登録の数え方 (`entered`・`left`) の性質。Windows 実機との照合は guest/wtsnotif.c の縦断試験。

use super::{Registration, Scope, Scopes, entered, left};
use crate::wtsapi32::cases::Wtsapi32Case;

/// どちらかの範囲。
fn any_scope() -> Scope {
    if kani::any() { Scope::This } else { Scope::All }
}

/// 種類は 0 と 1 だけが範囲になり、登録は数を一つ増やして外すと一つ減り、初めての範囲だけが最後のエラーを 0 にする。
#[kani::proof]
#[kani::unwind(1)]
fn wts_registrations() {
    let flags: u32 = kani::any();
    assert_eq!(Scope::of(flags).is_some(), flags < 2);

    let scope = any_scope();
    let Ok(first) = entered(None, scope) else { panic!("初めての登録が断られた") };
    assert!(first.fresh);
    assert_eq!(first.now, Registration { scopes: Scopes::One(scope), count: 1 });
    assert_eq!(left(first.now), None);

    let scopes = match kani::any::<u8>() {
        0 => Scopes::Both,
        1 => Scopes::Either,
        _ => Scopes::One(any_scope()),
    };
    let count: u32 = kani::any();
    kani::assume(count > 0);
    let held = Registration { scopes, count };
    match entered(Some(held), scope) {
        Ok(entered) => {
            assert_eq!(entered.now.count - 1, count);
            assert_eq!(entered.fresh, matches!(scopes, Scopes::One(other) if other != scope));
            let Some(back) = left(entered.now) else { panic!("二つ目の登録を外して無くなった") };
            assert_eq!(back.count, count);
        }
        Err(Wtsapi32Case::RegisteredAfterMixedRemoval) => assert_eq!(scopes, Scopes::Either),
        Err(Wtsapi32Case::RegistrationsRunOut) => assert_eq!(count, u32::MAX),
        Err(Wtsapi32Case::OtherThreadsWindow) => panic!("数え方はスレッドを見ない"),
        Err(Wtsapi32Case::UnknownServer | Wtsapi32Case::UnreadableServerName | Wtsapi32Case::UnwritableOut | Wtsapi32Case::HeapExhausted | Wtsapi32Case::ForeignMemory) => {
            panic!("数え方はサーバーもメモリも扱わない")
        }
    }
}
