//! 記憶域の要求にならない OVERLAPPED (パイプと NUL の読み書き、LockFileEx・UnlockFileEx) の、結果の置き場と済んだ知らせのイベント。
//!
//! 呼ぶと Internal が STATUS_PENDING になり、要求が装置に届いて済めば (失敗でも)、Internal に NTSTATUS、InternalHigh に
//! 転送量が入り、イベントがシグナルになる。その前に断られた要求は STATUS_PENDING を残す
//! (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。ファイルの読み書きは [`super::overlapped`] が扱う。

pub use sake_kernel32_core::pipe::table::types::Notice;
