//! sake: kome の上で、32 ビットの Windows の実行ファイルを動かすランタイム。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`pe`] | 実行ファイルの解析 |
//! | [`load`] | アドレス空間への配置、再配置、import の解決 |
//! | [`win`] | Windows Personality (API、ハンドル、スレッド環境、エラーコード、例外) |
//! | [`svc`] | Personality に依らないサービス (ファイル) |
//! | [`host`] | ホストとの境界 (記憶域、時計、コンソール) と、その偽物と実物 |
//! | [`mem`] | ゲストのメモリへの経路 (kome の対応づけと内容) |
//! | [`run`] | 実行統括 |
//! | [`session`] | 製品から動かす公開の接続 (起動・区切った実行・停止・状態・入出力) |
//! | [`end`] | 実行の終わり方 |
//! | [`text`] | ゲストの UTF-16 の文字列と、ホストへ渡す WTF-8 の名前 |
//!
//! 依存の向きは sake → kome と sake → sake-cpu だけである。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

// 単体試験の `#[test]` を、ライブラリの中の一覧 [`unit`] に足すものに替える。
#[cfg(feature = "unit")]
#[macro_use]
extern crate sake_unit_macros;

pub use sake_core::cases;
pub use sake_run::{compat, end};
pub use sake_host as host;
pub mod load;
pub use sake_pe as pe;
pub mod run;
pub mod session;
pub use sake_winfiles as svc;
pub use sake_text as text;
#[cfg(feature = "unit")]
pub mod unit;
pub mod win;
pub use sake_winapi::{portable_address, portable_as, portable_low, word_args};

pub use sake_mem::{copies, guest, mem};
