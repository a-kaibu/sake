//! 空の列を見た PeekMessageA の後で、列にメッセージが入る全ての道 (同じスレッドの投函・他のスレッドの投函・
//! タイマーの期限) で、次の PeekMessageA が取り出す (guest/peekquiet.c、Windows 実機の golden)。
//!
//! ゲストはタイマーを待つ間 API を呼ばずに PeekMessageA だけを回す。sake の kernelbase.dll の PeekMessageA は
//! 「列が空」の印のある間は互換層へ入らないので、印はタイマーの期限で消えなければならない
//! (crates/sake/src/win/user32/peek.rs の `clock_reached`)。期限が来るには時刻が進む要るので、命令ごとに時刻の
//! 進むホスト (step_cost が正) で動かす。

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;
#[cfg(test)]
#[path = "common/translate.rs"]
mod translate;

use sake::end::End;
use sake::run::{Options, Program};
use sake_host_fake::Behavior;
use sake_testkit::{PEEKQUIET, PEEKQUIET_EXIT, PEEKQUIET_GOLDEN};
use sake_wasm::dispatch::Limits;

/// 命令一つごとに `nanos` ナノ秒進むホスト。
fn stepping(nanos: u64) -> Behavior {
    Behavior { step_cost: kome::Duration::from_nanos(nanos), ..Behavior::default() }
}

const fn program() -> Program<'static> {
    Program::exe(PEEKQUIET)
}

/// 参照の実行器で、時刻の進み方の違うホストのどれでも Windows 実機と同じ。
#[test]
fn a_peek_loop_sees_every_way_a_message_arrives() {
    for nanos in [50, 100, 1_000, 10_000] {
        assert_eq!(scenario::matches_windows(program(), PEEKQUIET_GOLDEN, PEEKQUIET_EXIT, stepping(nanos)), Ok(()), "step_cost {nanos}");
    }
}

/// 翻訳した実行 (baseline・最適化の段) でも、参照の実行器と同じにタイマーを取り出し、空の列を回す間は互換層へ
/// 入らない。
#[test]
fn translated_peek_loops_see_the_timer() {
    let (outcome, seen, jit) = translate::same(program(), stepping(100), Options::default(), Limits::DEFAULT);
    assert_eq!(outcome.end, End::Exited { code: PEEKQUIET_EXIT, exception: None });
    assert_eq!(seen.stdout, PEEKQUIET_GOLDEN);
    // 空の列を回す PeekMessageA は翻訳したコードの中で答えるので、ブロックの呼び出し (互換層から翻訳したコード
    // への入り直し) は回した数に比例しない。印を立てないか、期限の前に消すと、回すたびに互換層へ出入りする
    // (印のある実行は約 110 回、無い実行は約 18,600 回)。
    let calls = jit.stats().calls;
    assert!(calls < 1_000, "PeekMessageA を回す間も互換層へ出入りしている: ブロックの呼び出し {calls} 回");
}
