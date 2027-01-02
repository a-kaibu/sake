//! Mac のコマンドの、ゲストのメモリも実行の文脈も知らない計算。
//!
//! 動的リンクのコマンドは `/usr/lib/libSystem.B.dylib` の関数を呼ぶ。Apple のファイルは使わず、同じ名前の関数を
//! 自前の機械語で作り ([`libsystem`])、実行ファイルの書き換えの表の番地をそこへ向ける ([`bind`])。

#[cfg(flux)]
extern crate flux_core;

pub mod accounts;
pub mod membership;
pub mod usage;
pub mod atfork;
pub mod condition;
pub mod rwlock;
pub mod advice;
pub mod vectors;
pub mod appkit;
pub mod attributes;
pub mod bind;
pub mod calendar;
pub mod math;
pub mod ctype;
pub mod foundation;
pub mod groups;
pub mod handling;
pub mod format;
pub mod heap;
pub mod identity;
pub mod kinfo;
pub mod libsystem;
pub mod locale;
pub mod locals;
pub mod message;
pub mod mode;
pub mod mutex;
pub mod poll;
pub mod random;
pub mod realpath;
pub mod semaphore;
pub mod signal;
pub mod number;
pub mod objc;
pub mod path;
pub mod pathconf;
pub mod plist;
pub mod reader;
pub mod socket;
pub mod sysconf;
pub mod sort;
pub mod spawn;
pub mod iconv;
pub mod zlib;
pub mod stdio;
pub mod strhash;
mod strings;
pub mod thread;
pub mod threads;
pub mod time;
pub mod working;
pub mod va;
pub mod zone;
