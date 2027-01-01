//! Linux Personality: 静的リンクの i386 と Arm64 の ELF の実行ファイルを、kome の上で動かす。
//!
//! | モジュール | 中身 | Linux の数値 |
//! | --- | --- | --- |
//! | [`abi`] | 実行ファイルの種類ごとの、番地の範囲と CPU の名前 | 番地の範囲 |
//! | [`elf`] | 実行ファイルの解析 | ELF の形式だけ |
//! | [`run`] | 実行統括 | 持たない |
//! | [`end`] | 実行の終わり方 | 持たない |
//! | [`input`] | 外から届くもの (標準入力と乱数) の口 | 持たない |
//! | [`stack`] | 最初のスタックの内容 | auxv の番号 |
//! | [`mman`] | mmap・munmap・mprotect・brk とスタックの伸び | 旗と置き場所 |
//! | [`calls`] | システムコールの意味と、CPU ごとの番号の表 | 番号 |
//! | [`machine`] | CPU と実行器。システムコールのレジスタと、例外のシグナル | 記述子の番号 |
//! | [`segments`] | set_thread_area の記述子とセレクタ | 記述子の番号と旗 |
//! | [`signals`] | シグナルごとの動作・止めているシグナル・別のスタック | シグナルの番号と旗 |
//! | `thread` | スレッドが自分について持つもの (使う人・名前・やり直せる区間) | 欄の長さ |
//! | [`errno`] | エラー番号 | errno |
//!
//! 数値を持たないモジュールは、他の OS の Personality と分け合えるように保つ。使われている範囲の表と、
//! 内容を置いた所 (使われていても、触れるまでは内容を置かない) は、分け合う crate の sake-process が持つ。
//! 正しさは本物の Linux で決める: 同じ実行ファイルをホストの Linux と sake の両方で動かし、出力と終わり方を比べる
//! (tests/native・tests/files・tests/arm64.rs)。扱わない使い方は、答えを作らずに [`end::End::Unsupported`] で止める。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

pub mod abi;
pub mod calls;
pub mod disk;
pub mod elf;
pub mod end;
pub mod implemented;
pub use sake_linux_core::errno;
use sake_linux_core::groups;
pub use sake_process::input;
pub use sake_process::space::Spaces;
pub mod machine;
pub mod mman;
mod pagecache;
pub mod run;
pub mod segments;
pub mod signals;
pub mod stack;
mod program;
mod thread;
mod usage;
