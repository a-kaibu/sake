//! 環境変数の並びと展開。
//!
//! kernel32 の `GetEnvironmentVariableA`・`SetEnvironmentVariableA`・`GetEnvironmentStringsA`・
//! `GetEnvironmentStrings`・`FreeEnvironmentStringsA`・`GetEnvironmentStringsW`・`FreeEnvironmentStringsW`・
//! `ExpandEnvironmentStringsA`)。
//!
//! 環境はプロセスが持つ「名前=値」の並びで、初めは空。名前は大文字と小文字を区別せずに比べ、並びは
//! Windows と同じく名前の大文字にした順に保つ。`GetEnvironmentStringsA` は呼ぶたびに今の並びの写しを
//! 新しい領域に置き (各項目を 0 で終え、最後にもう一つ 0)、`FreeEnvironmentStringsA` がそれを返す
//! (guest/environ.golden)。`GetEnvironmentStringsW` は同じ並びを既定の ANSI コードページから UTF-16 にした写しを
//! 置く (guest/envw.golden)。

pub mod calls;
mod cut;
pub mod expand;
mod store;

pub use cut::whole_before;
pub use store::{Entry, Environment, Form, Placed, Text};
