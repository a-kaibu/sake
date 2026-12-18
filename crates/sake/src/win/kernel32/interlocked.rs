//! kernel32 の InterlockedIncrement・InterlockedDecrement・InterlockedExchange。
//!
//! sake は関数の呼び出しの間に他のスレッドを進めないので、読んで書く一続きはそのまま不可分になる。
//! Windows 実機 (guest/krkrboot.golden) で測った規則: 増減は新しい値を、交換は前の値を返し、32 ビットで回る。
//! 4 の倍数でない番地も同じ。最後のエラーは変えない。

use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, At, api};
use crate::win::{Env, Reply, Windows};
use crate::end::End;

/// 不可分の操作の関数。
pub static APIS: [Api; 3] = [
    api!("kernel32", "InterlockedIncrement", interlocked_increment),
    api!("kernel32", "InterlockedDecrement", interlocked_decrement),
    api!("kernel32", "InterlockedExchange", interlocked_exchange),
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
/// - 前: なし
/// - 拒む: 読めないか書けなければ呼び出し元のスレッドのアクセス違反の返事
/// - 後: `target` へ `change(前の値)` を書き、`answer` が `New` なら書いた値、`Old` なら前の値を返す。最後のエラーは変えない (guest/krkrboot.golden) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読んだ後で書けずに止まる
fn exchange(win: &Windows, env: &mut Env<'_>, at: At, target: u32, change: impl FnOnce(u32) -> u32, answer: Answer) -> Result<Reply, End> {
    let old = match abi::read_value::<[u8; 4]>(win.core.process, env, Va::new(target)).or_raise(at)? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let new = change(old);
    if let Err(reply) = abi::write_bytes(win.core.process, env, Va::new(target), &new.to_le_bytes()).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(match answer {
        Answer::New => new,
        Answer::Old => old,
    }))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めないか書けなければアクセス違反の返事
/// - 後: 1 を足して (32 ビットで回る) 新しい値を返す (guest/krkrboot.golden の increment・increment.wrap・increment.odd) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — [`exchange`] と同じ
fn interlocked_increment(win: &mut Windows, env: &mut Env<'_>, at: At, [target]: [u32; 1]) -> Result<Reply, End> {
    exchange(win, env, at, target, |value| value.wrapping_add(1), Answer::New)
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めないか書けなければアクセス違反の返事
/// - 後: 1 を引いて (32 ビットで回る) 新しい値を返す (guest/krkrboot.golden の decrement・decrement.wrap) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — [`exchange`] と同じ
fn interlocked_decrement(win: &mut Windows, env: &mut Env<'_>, at: At, [target]: [u32; 1]) -> Result<Reply, End> {
    exchange(win, env, at, target, |value| value.wrapping_sub(1), Answer::New)
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めないか書けなければアクセス違反の返事
/// - 後: `value` を書いて前の値を返す (guest/krkrboot.golden の exchange・exchange.odd) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — [`exchange`] と同じ
fn interlocked_exchange(win: &mut Windows, env: &mut Env<'_>, at: At, [target, value]: [u32; 2]) -> Result<Reply, End> {
    exchange(win, env, at, target, move |_| value, Answer::Old)
}
