//! 実行の入口の値: 設定 ([`options`])、作品ごとの設定 ([`compat`])、終わり方 ([`end`])。実行の途中で使う、ゲストにもホストにも
//! 触れない部品として、呼び出しの連なりの標本 ([`sample`])、ホストへ渡して続いている出力 ([`standing`])、出している記憶域の要求
//! ([`flight`]) も持つ。
//!
//! この crate は `sake` を引かないので、実行の文脈もゲストの状態も名指せない。

#[cfg(flux)]
extern crate flux_core;

pub mod compat;
pub mod end;
pub mod flight;
pub mod options;
pub mod sample;
pub mod standing;
