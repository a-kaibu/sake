//! `InterlockedIncrement`・`InterlockedDecrement`・`InterlockedExchange`・`InterlockedExchangeAdd`・
//! `InterlockedCompareExchange`・`InitializeSListHead`。
//!
//! sake は関数の呼び出しの間に他のスレッドを進めないので、読んで書く一続きはそのまま不可分になる。
//! Windows 実機 (guest/krkrboot.golden) で測った規則: 増減は新しい値を、交換は前の値を返し、32 ビットで回る。
//! 4 の倍数でない番地も同じ。最後のエラーは変えない。足す交換と比べる交換は前の値を返す。どれも読んで書く一つの
//! 命令なので、読めない番地でも、比べて違うときでも、触れられなければ書くアクセス違反 (guest/intercmp.golden)。
//! `InitializeSListHead` は頭の 8 バイトを 0 にする (guest/sysmisc.golden の slist.*)。

pub mod slist;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::memory::regions::At;

/// 32 ビットの値の書き換え方。
#[derive(Clone, Copy, Debug)]
enum Change {
    /// 足す (32 ビットで回る)。
    Add(u32),
    /// 置き換える。
    Set(u32),
    /// 前の値が `comparand` のときだけ `value` にする。
    Compare { value: u32, comparand: u32 },
}

impl Change {
    /// 前の値 `old` の次の値。
    ///
    /// # 契約
    /// - 後: `Add` は 32 ビットで回る和、`Set` はその値、`Compare` は前の値が `comparand` と同じなら `value`、違えば前の値のまま @kani(interlocked_values) @kani(interlocked_compared)
    const fn after(self, old: u32) -> u32 {
        match self {
            Change::Add(amount) => At { base: old, offset: amount }.address(),
            Change::Set(value) => value,
            Change::Compare { value, comparand } => {
                if old == comparand { value } else { old }
            }
        }
    }
}

/// `target` を `change` で書き換え、書いた新しい値を返す。
fn new_value(mut guest: Guest<'_>, target: Va, change: Change) -> Result<Answer, Halt> {
    let old = guest.modify(target, |old| change.after(old))?;
    Ok(Answer::new(change.after(old)))
}

/// `target` を `change` で書き換え、前の値を返す。
fn old_value(mut guest: Guest<'_>, target: Va, change: Change) -> Result<Answer, Halt> {
    guest.modify(target, |old| change.after(old)).map(Answer::new)
}

/// `InterlockedIncrement`: 1 を足して新しい値を返す。
///
/// # Errors
///
/// 書けないか、内部の障害。
///
/// # 契約
/// - 後: 上の通り (guest/krkrboot.golden の increment・increment.wrap・increment.odd) @test(each_exchange_answers_its_value) @test(sake::translated guest::krkrboot::the_translated_run_matches_windows)
pub fn interlocked_increment(guest: Guest<'_>, (target,): (Va,)) -> Result<Answer, Halt> {
    new_value(guest, target, Change::Add(1))
}

/// `InterlockedDecrement`: 1 を引いて新しい値を返す。
///
/// # Errors
///
/// 書けないか、内部の障害。
///
/// # 契約
/// - 後: 上の通り (guest/krkrboot.golden の decrement・decrement.wrap) @test(each_exchange_answers_its_value) @test(sake::translated guest::krkrboot::the_translated_run_matches_windows)
pub fn interlocked_decrement(guest: Guest<'_>, (target,): (Va,)) -> Result<Answer, Halt> {
    new_value(guest, target, Change::Add(u32::MAX))
}

/// `InterlockedExchange`: `value` を書いて前の値を返す。
///
/// # Errors
///
/// 書けないか、内部の障害。
///
/// # 契約
/// - 後: 上の通り (guest/krkrboot.golden の exchange・exchange.odd) @test(each_exchange_answers_its_value) @test(sake::translated guest::krkrboot::the_translated_run_matches_windows)
pub fn interlocked_exchange(guest: Guest<'_>, (target, value): (Va, Number)) -> Result<Answer, Halt> {
    old_value(guest, target, Change::Set(value.0))
}

/// `InterlockedExchangeAdd`: `value` を足して前の値を返す。
///
/// # Errors
///
/// 書けないか、内部の障害。
///
/// # 契約
/// - 後: 上の通り (guest/intercmp.golden の add.*) @test(each_exchange_answers_its_value) @test(sake::guests intercmp::the_default_host_matches_windows)
pub fn interlocked_exchange_add(guest: Guest<'_>, (target, value): (Va, Number)) -> Result<Answer, Halt> {
    old_value(guest, target, Change::Add(value.0))
}

/// `InterlockedCompareExchange`: 前の値が `comparand` なら `value` にし、どちらも前の値を返す。
///
/// # Errors
///
/// 書けないか、内部の障害。
///
/// # 契約
/// - 後: 上の通り (guest/intercmp.golden の compare.*・guest/cmpxchg.golden) @test(each_exchange_answers_its_value) @test(sake::guests cmpxchg::the_default_host_matches_windows)
pub fn interlocked_compare_exchange(guest: Guest<'_>, (target, value, comparand): (Va, Number, Number)) -> Result<Answer, Halt> {
    old_value(guest, target, Change::Compare { value: value.0, comparand: comparand.0 })
}

/// SLIST_HEADER の大きさ (x86 は次の項目の 4 バイトと深さの 2 バイトと数の 2 バイト)。
const SLIST_HEADER: usize = 8;

/// 空のリストの頭 (次の項目 NULL、深さ 0、数 0)。
///
/// # 契約
/// - 後: 次の項目・深さ・数が全て 0 の 8 バイト (guest/sysmisc.golden の slist.*) @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(slist_empty_header)
const fn empty_slist_header() -> [u8; SLIST_HEADER] {
    [0; SLIST_HEADER]
}

/// `InitializeSListHead`: 頭の 8 バイトを 0 にする (前後は変えない。8 の倍数でない番地も同じ)。
///
/// # Errors
///
/// 書けないか、内部の障害。
///
/// # 契約
/// - 後: 上の通り (guest/sysmisc.golden の slist.aligned・slist.off4) @test(each_exchange_answers_its_value) @test(sake::guests sysmisc::the_default_host_matches_windows)
pub fn initialize_slist_head(mut guest: Guest<'_>, (head,): (Va,)) -> Result<Answer, Halt> {
    guest.write(head, &empty_slist_header())?;
    Ok(Answer::new(0))
}
