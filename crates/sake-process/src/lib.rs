//! Unix の Personality (sake-linux・sake-mac) の共通の土台。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`areas`] | 使われている範囲の表と空きの探し方 |
//! | [`demand`] | 使われていても触れるまで内容を置かないメモリと、触れながらの写し |
//! | [`space`] | 一つのプロセスのアドレス空間 (kome の対応づけと内容) と、実行権を借りて命令を実行する一回分 |
//! | [`abort`] | 実行を止める、ゲストの結果でない理由 |
//!
//! システムコールの番号・errno・旗・シグナル・番地の決め方と、CPU の種類は知らない。それらは OS ごとの crate が持つ。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (sake-lint の flux-scope)。
#[cfg(flux)]
extern crate flux_core;

pub mod abort;
pub mod areas;
pub mod demand;
pub mod space;
