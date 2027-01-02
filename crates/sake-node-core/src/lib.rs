//! sake-node の純粋な計算。JavaScript を呼ばず、[`sake-node`](../sake_node/index.html) がその答えを渡して呼ぶ。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`wire`] | JavaScript と受け渡す番号とバイトの形 |
//! | [`batches`] | V8 に持たせている module と、その Wasm のバイト数 |
//! | [`clock`] | 保存した時刻から続ける時計 |
//! | [`stdin`] | 初めに全て届いている標準入力 |
//! | [`counts`] | 翻訳の数と、残りの命令の数 |
//! | [`given`] | 記録・再生・縮小で実行するものに添える指定 |

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

pub mod batches;
pub mod clock;
pub mod counts;
pub mod given;
pub mod stdin;
pub mod wire;
