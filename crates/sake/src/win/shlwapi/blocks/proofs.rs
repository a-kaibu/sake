//! 写しとブロックの規則の、任意の番地とプロセスについての性質。Windows 実機との照合は guest/shlmisc.c の縦断試験。

use super::{HEAD, Owner, duplicate_size, freed, locked, owner_of};

/// 任意の持ち主。
fn any_owner() -> Owner {
    if kani::any() { Owner::Here } else { Owner::Nowhere }
}

/// 0 と自分の番号だけに答え、二つを取り違えない。
#[kani::proof]
#[kani::unwind(1)]
fn shared_owners() {
    let process: u32 = kani::any();
    let own: u32 = kani::any();
    kani::assume(own != 0);
    match owner_of(process, own) {
        Some(Owner::Nowhere) => assert!(process == 0),
        Some(Owner::Here) => assert!(process == own),
        None => assert!(process != 0 && process != own),
    }
}

/// 番地を渡すのも返すのも、自分のブロックを自分が問うときだけで、番地はハンドルの頭の後ろ。NULL とプロセス 0 は何もしない。
#[kani::proof]
#[kani::unwind(1)]
fn shared_locks() {
    let shared: u32 = kani::any();
    // ヒープのブロックは空間の終わりに触れない。
    kani::assume(shared <= u32::MAX - HEAD);
    let kept = if kani::any() { Some(any_owner()) } else { None };
    let asked = any_owner();
    let place = locked(shared, kept, asked);
    match place {
        Some(0) => assert!(shared == 0 || asked == Owner::Nowhere),
        Some(place) => assert!(kept == Some(Owner::Here) && asked == Owner::Here && place == shared + HEAD),
        None => assert!(shared != 0 && kept != Some(Owner::Here)),
    }
    assert!(freed(shared, kept, asked) == place.map(|place| place != 0));
}

/// 写しの大きさは終わりの 0 を含み、あふれない。
#[kani::proof]
#[kani::unwind(1)]
fn duplicate_sizes() {
    let units: usize = kani::any();
    match duplicate_size(units) {
        Some(size) => assert!(size >= 2 && size as u64 == (units as u64 + 1) * 2),
        None => assert!(units as u64 >= u64::from(u32::MAX / 2)),
    }
}
