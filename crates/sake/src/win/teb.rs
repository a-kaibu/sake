//! スレッド環境 (TEB) の中の、互換層の書く欄の位置。ゲストの C の kernelbase.dll も同じ位置を使う。

/// 例外の登録の連なりの先頭。
pub const TEB_EXCEPTION_LIST: u32 = 0x00;
/// スタックの高い側の端。
pub const TEB_STACK_BASE: u32 = 0x04;
/// スタックの確定した低い側の端。
pub const TEB_STACK_LIMIT: u32 = 0x08;
pub(super) const TEB_SELF: u32 = 0x18;
pub(super) const TEB_PROCESS_ID: u32 = 0x20;
pub(super) const TEB_THREAD_ID: u32 = 0x24;
pub(super) const TEB_PEB: u32 = 0x30;
pub(super) const TEB_LAST_ERROR: u32 = 0x34;
/// スレッド環境の、TLS の内容への指し先の表 (ThreadLocalStoragePointer) の場所。
pub(super) const TEB_TLS_POINTER: u32 = 0x2C;
