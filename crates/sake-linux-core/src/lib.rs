//! Linux Personality の、ゲストにも kome にも触れない判断。値を受けて値を返す。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`errno`] | エラー番号 |
//! | [`groups`] | プロセスグループとセッション、`kill` と `wait4` の相手 |
//! | [`signal`] | シグナルの番号と、既定の動作 |

// Flux の標準ライブラリの篩型。全ての製品の crate が読む。
#[cfg(flux)]
extern crate flux_core;

pub mod errno;
pub mod groups;
pub mod signal;
