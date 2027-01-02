//! 例外の処理 (kernel32): ハンドラの登録と、構造化例外 (SEH) の配送。
//!
//! 配送は FS:[0] に積んだ例外ハンドラの連なりを、Windows の x86 の KiUserExceptionDispatcher・RtlDispatchException・
//! RtlUnwind と同じ順と引数で呼ぶ。例外が起きると、スレッドのスタックの下へ CONTEXT ([`context`])、例外の記録
//! ([`record`])、配送の状態 ([`block`]) を置き、連なりの登録を内側から順に確かめて、ハンドラを
//! `handler(記録, 登録, CONTEXT, 配送の文脈)` (cdecl) で呼ぶ。呼ぶ間は、入れ子の例外のための登録を連なりの先頭に積む
//! (Windows の RtlpExecuteHandler2 と同じ)。ハンドラは境界の入口 ([`thread::Gates::returned`]) へ戻り、その答え (EAX) で次を
//! 決める ([`returned`])。配送の状態はゲストのスタックに置くので、ハンドラが RtlUnwind で抜け出せば (Windows と同じく) 捨てられる。
//!
//! スレッドは連なりの底に登録を一つ持って始まる (Windows の RtlUserThreadStart の __except)。底のハンドラ ([`bottom`]) は
//! 未処理の例外の関数 (SetUnhandledExceptionFilter) を呼び、続けるのでなければ底まで巻き戻してプロセスを例外の番号で
//! 終える。底に届く前に連なりが終わるか壊れていれば (呼べないハンドラ、NO_SEH の像、SafeSEH の表に無いハンドラ)、関数も
//! 巻き戻しも無しに例外の番号で終える。番号・フラグ・引数・CONTEXT の欄は Windows 実機の値 (guest/seh*.golden)。
//!
//! どの処理もスレッドの状態とゲストのメモリ ([`thread::Delivering`]) だけを変え、カーネルに頼むことは
//! [`thread::Outcome`] で返す。

pub mod answers;
pub mod block;
pub mod bottom;
pub mod calls;
pub mod context;
pub mod debugger;
pub mod dispatch;
pub mod guard;
pub mod handlers;
pub mod print;
#[cfg(kani)]
mod proofs;
pub mod raising;
pub mod record;
pub mod requests;
pub mod returned;
#[cfg(test)]
mod tests;
pub mod thread;
pub mod trap;
pub mod unwind;
pub mod vectored;
