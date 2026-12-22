//! kernel32 の InterlockedIncrement・InterlockedDecrement・InterlockedExchange・InterlockedExchangeAdd・
//! InterlockedCompareExchange・InitializeSListHead。
//!
//! sake は関数の呼び出しの間に他のスレッドを進めないので、読んで書く一続きはそのまま不可分になる。
//! Windows 実機 (guest/krkrboot.golden) で測った規則: 増減は新しい値を、交換は前の値を返し、32 ビットで回る。
//! 4 の倍数でない番地も同じ。最後のエラーは変えない。足す交換と比べる交換は前の値を返す。どれも読んで書く一つの
//! 命令なので、読めない番地でも、比べて違うときでも、触れられなければ書くアクセス違反 (guest/intercmp.golden)。
//! InitializeSListHead は頭の 8 バイトを 0 にする (guest/sysmisc.golden の slist.*)。

use crate::guest::Va;
use crate::win::api::{Api, api};
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

pub(super) mod slist;

/// 不可分の操作の関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "InitializeSListHead", initialize_slist_head),
    api!(Kernel32, "InterlockedIncrement", interlocked_increment),
    api!(Kernel32, "InterlockedDecrement", interlocked_decrement),
    api!(Kernel32, "InterlockedExchange", interlocked_exchange),
    api!(Kernel32, "InterlockedExchangeAdd", interlocked_exchange_add),
    api!(Kernel32, "InterlockedCompareExchange", interlocked_compare_exchange),
];

/// `target` の 32 ビットを `change` で書き換え、`answer(前の値)` を返す。
///
/// # 契約
/// - 拒む: 書けなければ呼び出し元のスレッドの書くアクセス違反の返事 (読めない番地でも書く触れ方)
/// - 後: `target` へ `change(前の値)` を書き、`answer(前の値)` を返す。最後のエラーは変えない (guest/krkrboot.golden・guest/intercmp.golden) @test(the_krkrboot_scenario_translated_matches_windows) @test(sake::guests intercmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn<F, G>(&mut Ctx<Kernel32>, u32, F, G) -> Result<Reply, End>)]
fn exchange<F: Fn(u32) -> u32, G: FnOnce(u32) -> u32>(ctx: &mut Ctx<'_, '_, Kernel32>, target: u32, change: F, answer: G) -> Result<Reply, End> {
    Ok(match ctx.modify_or_raise(Va::new(target), change)? {
        Ok(old) => Reply::Return(answer(old)),
        Err(reply) => reply,
    })
}

/// 増やした値。
///
/// # 契約
/// - 後: 1 を足した値 (32 ビットで回る) @kani(interlocked_values)
///
/// 篩型で絞らない: 値はどの値でも (32 ビットで回るか写すだけ)
#[flux_rs::sig(fn(u32) -> u32)]
const fn increased(value: u32) -> u32 {
    value.wrapping_add(1)
}

/// 減らした値。
///
/// # 契約
/// - 後: 1 を引いた値 (32 ビットで回る) @kani(interlocked_values)
///
/// 篩型で絞らない: 値はどの値でも (32 ビットで回るか写すだけ)
#[flux_rs::sig(fn(u32) -> u32)]
const fn decreased(value: u32) -> u32 {
    value.wrapping_sub(1)
}

/// 比べる交換で書く値。
///
/// # 契約
/// - 後: 前の値が `comparand` と同じなら `value`、違えば前の値のまま @kani(interlocked_values)
///
/// 篩型で絞らない: 値はどの値でも (32 ビットで回るか写すだけ)
#[flux_rs::sig(fn(u32, u32, u32) -> u32)]
const fn compared(old: u32, value: u32, comparand: u32) -> u32 {
    if old == comparand { value } else { old }
}

/// # 契約
/// - 拒む: 書けなければ書くアクセス違反の返事
/// - 後: 1 を足して (32 ビットで回る) 新しい値を返す (guest/krkrboot.golden の increment・increment.wrap・increment.odd) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`exchange`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn interlocked_increment(ctx: &mut Ctx<'_, '_, Kernel32>, (target,): (u32,)) -> Result<Reply, End> {
    exchange(ctx, target, increased, increased)
}

/// # 契約
/// - 拒む: 書けなければ書くアクセス違反の返事
/// - 後: 1 を引いて (32 ビットで回る) 新しい値を返す (guest/krkrboot.golden の decrement・decrement.wrap) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`exchange`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn interlocked_decrement(ctx: &mut Ctx<'_, '_, Kernel32>, (target,): (u32,)) -> Result<Reply, End> {
    exchange(ctx, target, decreased, decreased)
}

/// # 契約
/// - 拒む: 書けなければ書くアクセス違反の返事
/// - 後: `value` を書いて前の値を返す (guest/krkrboot.golden の exchange・exchange.odd) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`exchange`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn interlocked_exchange(ctx: &mut Ctx<'_, '_, Kernel32>, (target, value): (u32, u32)) -> Result<Reply, End> {
    exchange(ctx, target, move |_| value, |old| old)
}

/// # 契約
/// - 拒む: 書けなければ書くアクセス違反の返事
/// - 後: `value` を足して (32 ビットで回る) 前の値を返す (guest/intercmp.golden の add.*) @test(sake::guests intercmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`exchange`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn interlocked_exchange_add(ctx: &mut Ctx<'_, '_, Kernel32>, (target, value): (u32, u32)) -> Result<Reply, End> {
    exchange(ctx, target, move |old| old.wrapping_add(value), |old| old)
}

/// # 契約
/// - 拒む: 書けなければ書くアクセス違反の返事
/// - 後: 前の値が `comparand` なら `value` を書き、違えば書き換えず、どちらも前の値を返す (guest/intercmp.golden の compare.*) @test(sake::guests intercmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`exchange`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn interlocked_compare_exchange(ctx: &mut Ctx<'_, '_, Kernel32>, (target, value, comparand): (u32, u32, u32)) -> Result<Reply, End> {
    exchange(ctx, target, move |old| compared(old, value, comparand), |old| old)
}

/// SLIST_HEADER の大きさ (x86 は次の項目の 4 バイトと深さの 2 バイトと数の 2 バイト)。
const SLIST_HEADER: usize = 8;

/// 空のリストの頭 (次の項目 NULL、深さ 0、数 0)。
///
/// # 契約
/// - 後: 次の項目・深さ・数が全て 0 の 8 バイト (guest/sysmisc.golden の slist.*) @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(slist_empty_header)
#[flux_rs::sig(fn() -> [u8; _])]
const fn empty_slist_header() -> [u8; SLIST_HEADER] {
    let next = 0u32.to_le_bytes();
    let [depth_low, depth_high] = 0u16.to_le_bytes();
    let [count_low, count_high] = 0u16.to_le_bytes();
    let [n0, n1, n2, n3] = next;
    [n0, n1, n2, n3, depth_low, depth_high, count_low, count_high]
}

/// `InitializeSListHead(頭)`: 空の一方向の不可分のリストにする。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: 頭の 8 バイトを 0 にする (前後は変えない)。8 の倍数でない番地も同じ。最後のエラーは変えない (guest/sysmisc.golden の slist.aligned・slist.off4) @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn initialize_slist_head(ctx: &mut Ctx<'_, '_, Kernel32>, (head,): (u32,)) -> Result<Reply, End> {
    if let Err(reply) = ctx.write_or_raise(Va::new(head), &empty_slist_header())? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

#[cfg(kani)]
mod proofs;
