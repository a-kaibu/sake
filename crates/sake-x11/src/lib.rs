//! X11 のサーバー (X Window System Protocol, X11R7.7)。接続ごとのバイト列を受けてバイト列を返すだけで、ソケットもゲストも
//! ホストも知らない。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`server`] | 接続・資源・要求の実行・入力・画面の木 |
//! | [`region`] | 長方形の集まりの和・差 (X の並び方) |
//! | `wire` | 要求の欄を読み、返事と出来事を書く |
//! | `atom` | 名前と番号の表 |
//! | `font` | 中核の字形 `fixed` の寸法 |
//! | [`keyboard`] | キーの割り当てと、文字を打つ打鍵 |
//!
//! 正しさは本物の X サーバー (X.Org の Xvfb) で決める: 同じ要求の列を両方に送り、返事・誤り・出来事を比べる
//! (tests/xvfb.rs)。扱わない要求や使い方は、返事を作らずに [`Unsupported`] で止める。

// Flux の標準ライブラリの篩型。全ての製品の crate が読む。
#[cfg(flux)]
extern crate flux_core;

mod atom;
mod font;
pub mod keyboard;
pub mod region;
pub mod server;
mod wire;

pub use self::server::{Client, Gone, Server, Unsupported};
