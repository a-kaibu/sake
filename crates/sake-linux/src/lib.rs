//! Linux Personality: 静的リンクの i386 の ELF の実行ファイルを、kome の上で動かす。
//!
//! | モジュール | 中身 | Linux の数値 |
//! | --- | --- | --- |
//! | [`elf`] | 実行ファイルの解析 | ELF の形式だけ |
//! | `areas` | 使われている範囲の表 (VMA) と空きの探し方 | 持たない |
//! | [`space`] | 内容を置いた所 (kome の対応づけと内容)。使われていても、触れるまでは内容を置かない | 持たない |
//! | [`run`] | 実行統括 | 持たない |
//! | [`end`] | 実行の終わり方 | 持たない |
//! | [`input`] | 外から届くもの (標準入力と乱数) の口 | 持たない |
//! | [`stack`] | 最初のスタックの内容 | auxv の番号 |
//! | [`mman`] | mmap・munmap・mprotect・brk とスタックの伸び | 旗と置き場所 |
//! | [`calls`] | システムコールの番号・引数・戻し方 | 番号 |
//! | [`segments`] | set_thread_area の記述子とセレクタ | 記述子の番号と旗 |
//! | [`signals`] | シグナルごとの動作・止めているシグナル・別のスタック | シグナルの番号と旗 |
//! | `thread` | スレッドが自分について持つもの (使う人・名前・やり直せる区間) | 欄の長さ |
//! | [`errno`] | エラー番号 | errno |
//!
//! 数値を持たないモジュールは、他の OS の Personality と分け合えるように保つ (sake-lint の `linux-abi-contained`)。
//! 正しさは本物の Linux で決める: 同じ実行ファイルをホストの Linux と sake の両方で動かし、出力と終わり方を比べる
//! (tests/native.rs)。扱わない使い方は、答えを作らずに [`end::End::Unsupported`] で止める。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。sake-lint の flux-scope。
#[cfg(flux)]
extern crate flux_core;

mod areas;
pub mod calls;
pub mod elf;
pub mod end;
pub mod errno;
pub mod input;
pub mod mman;
pub mod run;
pub mod segments;
pub mod signals;
pub mod space;
pub mod stack;
mod thread;
