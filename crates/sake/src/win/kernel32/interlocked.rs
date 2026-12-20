//! kernel32 の InterlockedIncrement・InterlockedDecrement・InterlockedExchange。
//!
//! sake は関数の呼び出しの間に他のスレッドを進めないので、読んで書く一続きはそのまま不可分になる。
//! Windows 実機 (guest/krkrboot.golden) で測った規則: 増減は新しい値を、交換は前の値を返し、32 ビットで回る。
//! 4 の倍数でない番地も同じ。最後のエラーは変えない。

use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api};
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 不可分の操作の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "InterlockedIncrement", interlocked_increment),
    api!(Kernel32, "InterlockedDecrement", interlocked_decrement),
    api!(Kernel32, "InterlockedExchange", interlocked_exchange),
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
    let at = ctx.at();
    let old = match abi::read_value::<[u8; 4]>(ctx.process(), ctx.env(), Va::new(target)).or_raise(at)? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let new = change(old);
    if let Err(reply) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(target), &new.to_le_bytes()).or_raise(at)? {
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
