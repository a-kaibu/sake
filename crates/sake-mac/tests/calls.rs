//! 本物の macOS 26 の、システムコールの答えとの照合。
//!
//! ファイルの操作の列 14,509 件 (sake-files の tests/macos) は、番号・旗・errno・ゲストのメモリの受け渡しまで通して比べる。
//! メモリの操作の列 2,444 件 (macos/memory.txt) は、確かめていない使い方に当たる所まで比べる。


#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "calls/guest.rs"]
mod guest;
#[cfg(test)]
#[path = "calls/lines.rs"]
mod lines;
#[cfg(test)]
#[path = "calls/recorded.rs"]
mod recorded;
#[cfg(test)]
#[path = "calls/process.rs"]
mod process;
#[cfg(test)]
#[path = "calls/net.rs"]
mod net;
#[cfg(test)]
#[path = "calls/outlets.rs"]
mod outlets;
#[cfg(test)]
#[path = "calls/mappings.rs"]
mod mappings;
#[cfg(test)]
#[path = "calls/input.rs"]
mod input;
