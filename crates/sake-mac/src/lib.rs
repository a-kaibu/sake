//! sake-mac: Mac Personality。x86-64 のコマンドを kome の上で動かす。
//!
//! 本物のカーネル (XNU) は使わず、システムコールの意味をここに書く。オラクルは本物の macOS 26 の答えで、komodaru/kikizake の
//! mac/ にある。分担は次の通り。
//!
//! - 実行ファイルの読み方は sake-macho、命令の意味は sake-x64、アドレス空間と実行の一回分は sake-process、ファイルの意味は sake-files。
//! - [`stack`][]: 始めのスタックの並び。
//! - [`calls`][]: システムコールの番号・旗・errno と、ゲストのメモリとの受け渡し。Mac の番号と errno を知るのはここだけ。
//! - [`mman`][]: 利用者の番地と、その上のシステムコール (mmap など)。権限と対応づけの旗を知るのはここだけ。
//! - `shares`: ファイルと内容を共有する対応づけの写しを、ファイルの層と同じに保つ。
//! - `flags`: `open` と `fcntl` の旗の読み書き (副作用の無い計算)。
//! - `transfer`: `write` の行き先と `lseek` の基点 (副作用の無い計算)。
//! - `dynamic`: 動的リンクのコマンドの、番地の書き換えと `main` の呼び方。計算は sake-mac-core。
//! - [`home`][]: 始めのファイルの層。
//! - [`run`][]: 実行の統括。
//!
//! 確かめていない使い方に当たれば、推測の答えを返さずに [`end::End::Unsupported`] で止まる。

// Flux の標準ライブラリの篩型。全ての製品の crate が読む。
#[cfg(flux)]
extern crate flux_core;

pub mod calls;
mod dynamic;
pub mod end;
mod flags;
pub mod home;
pub use sake_process::input;
pub mod mman;
mod remembering;
pub use remembering::Remembering;
pub mod run;
mod shares;
mod stat;
mod transfer;
pub mod stack;
