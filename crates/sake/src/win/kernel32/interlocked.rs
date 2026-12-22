//! kernel32 の InterlockedIncrement・InterlockedDecrement・InterlockedExchange・InterlockedCompareExchange・InitializeSListHead。
//!
//! sake は関数の呼び出しの間に他のスレッドを進めないので、読んで書く一続きはそのまま不可分になる。
//! Windows 実機 (guest/krkrboot.golden) で測った規則: 増減は新しい値を、交換は前の値を返し、32 ビットで回る。
//! 比べて換えるもの (guest/cmpxchg.golden) は、前の値が比べる値と同じときだけ書き、いつも前の値を返す。
//! 4 の倍数でない番地も同じ。最後のエラーは変えない。
//! InitializeSListHead は頭の 8 バイトを 0 にする (guest/sysmisc.golden の slist.*)。

use crate::guest::Va;
use crate::win::api::{Api, api};
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 不可分の操作の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "InitializeSListHead", initialize_slist_head),
    api!(Kernel32, "InterlockedIncrement", interlocked_increment),
    api!(Kernel32, "InterlockedDecrement", interlocked_decrement),
    api!(Kernel32, "InterlockedExchange", interlocked_exchange),
    api!(Kernel32, "InterlockedCompareExchange", interlocked_compare_exchange),
];

/// 返す値。
#[derive(Clone, Copy, Debug)]
enum Answer {
    /// 書いた新しい値。
    New,
    /// 書く前の値。
    Old,
}

/// `target` の 32 ビットを `change` で書き換え、`answer` の値を返す。
///
/// # 契約
/// - 拒む: 読めないか書けなければ呼び出し元のスレッドのアクセス違反の返事
/// - 後: `target` へ `change(前の値)` を書き、`answer` が `New` なら書いた値、`Old` なら前の値を返す。最後のエラーは変えない (guest/krkrboot.golden) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読んだ後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn<F>(&mut Ctx<Kernel32>, u32, F, Answer) -> Result<Reply, End>)]
fn exchange<F: FnOnce(u32) -> u32>(ctx: &mut Ctx<'_, '_, Kernel32>, target: u32, change: F, answer: Answer) -> Result<Reply, End> {
    let old = match ctx.read_or_raise::<[u8; 4]>(Va::new(target))? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let new = change(old);
    if let Err(reply) = ctx.write_or_raise(Va::new(target), &new.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(match answer {
        Answer::New => new,
        Answer::Old => old,
    }))
}

/// # 契約
/// - 拒む: 読めないか書けなければアクセス違反の返事
/// - 後: 1 を足して (32 ビットで回る) 新しい値を返す (guest/krkrboot.golden の increment・increment.wrap・increment.odd) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`exchange`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn interlocked_increment(ctx: &mut Ctx<'_, '_, Kernel32>, (target,): (u32,)) -> Result<Reply, End> {
    exchange(ctx, target, |value| value.wrapping_add(1), Answer::New)
}

/// # 契約
/// - 拒む: 読めないか書けなければアクセス違反の返事
/// - 後: 1 を引いて (32 ビットで回る) 新しい値を返す (guest/krkrboot.golden の decrement・decrement.wrap) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`exchange`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn interlocked_decrement(ctx: &mut Ctx<'_, '_, Kernel32>, (target,): (u32,)) -> Result<Reply, End> {
    exchange(ctx, target, |value| value.wrapping_sub(1), Answer::New)
}

/// # 契約
/// - 拒む: 読めないか書けなければアクセス違反の返事
/// - 後: `value` を書いて前の値を返す (guest/krkrboot.golden の exchange・exchange.odd) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`exchange`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn interlocked_exchange(ctx: &mut Ctx<'_, '_, Kernel32>, (target, value): (u32, u32)) -> Result<Reply, End> {
    exchange(ctx, target, move |_| value, Answer::Old)
}

/// 語の値 `old` を `compare` と比べて換えた後の値。
///
/// # 契約
/// - 後: `old` が `compare` と同じなら `value`、違えば `old` @test(sake::guests cmpxchg::the_default_host_matches_windows) @kani(interlocked_compared)
///
/// 篩型で絞らない: 語はどの値でも (比べて選ぶだけ)
#[flux_rs::sig(fn(u32, u32, u32) -> u32)]
const fn compared(old: u32, compare: u32, value: u32) -> u32 {
    if old == compare { value } else { old }
}

/// # 契約
/// - 拒む: 読めないか書けなければアクセス違反の返事
/// - 後: 前の値が `compare` と同じなら `value` を書き、前の値を返す (guest/cmpxchg.golden) @test(sake::guests cmpxchg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`exchange`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn interlocked_compare_exchange(ctx: &mut Ctx<'_, '_, Kernel32>, (target, value, compare): (u32, u32, u32)) -> Result<Reply, End> {
    exchange(ctx, target, move |old| compared(old, compare, value), Answer::Old)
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
