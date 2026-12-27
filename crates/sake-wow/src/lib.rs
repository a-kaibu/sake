//! 16 ビットの Windows (3.x) のプログラムの関数。引数の幅を変えて、32 ビットの関数で行う。
//!
//! 状態と計算は sake-win16-core にあり、状態は sake の持つもの ([`sake::win::win16::Win16`]) を文脈から借りる。16 ビットの関数と 32 ビットの
//! 関数の間の移り方は [`gate`] にあり、sake は [`STEPS`] だけを知る。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`gate`] | 16 ビットの入口・割り込み・例外で止まった後の処理 |
//! | [`guest`] | ゲストのメモリの、16 ビットの番地での読み書き |
//! | [`thunk`] | 引数の幅を変えるだけで 32 ビットの関数に渡せる関数 |
//! | [`message`] | 二つの幅のウィンドウの手続きの間のメッセージ |
//! | [`window`] | 窓の値と CallWindowProc、手続きの番地の渡し方 |
//! | [`blocks`] | 大域ヒープの領域 |
//! | [`loads`] | 資源の読み込み |
//! | [`kernel`]・[`user`]・[`gdi`]・[`win87em`] | モジュールごとの関数 |

#[cfg(flux)]
extern crate flux_core;

mod blocks;
mod gate;
mod gdi;
mod guest;
mod kernel;
mod loads;
mod message;
mod thunk;
mod user;
mod win87em;
mod window;

use sake::win::win16::Steps16;

/// sake に渡す、16 ビットのプログラムの関数。
pub const STEPS: Steps16 = Steps16 { offers: |module, name| kernel::find(module, name).is_some(), stopped: gate::stopped, resumed: gate::resumed, procedure: gate::procedure };
