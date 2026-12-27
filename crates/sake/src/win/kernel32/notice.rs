//! 記憶域の要求にならない OVERLAPPED (パイプと NUL の読み書き、LockFileEx・UnlockFileEx) の、結果の置き場と済んだ知らせのイベント。
//!
//! 呼ぶと Internal が STATUS_PENDING になり、要求が装置に届いて済めば (失敗でも)、Internal に NTSTATUS、InternalHigh に
//! 転送量が入り、イベントがシグナルになる。その前に断られた要求は STATUS_PENDING を残す
//! (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。ファイルの読み書きは [`super::overlapped`] が扱う。

use sake_save::Save;
use kome::ObjectId;

use crate::guest::Va;

/// 済んだ要求の結果を書く所と、シグナルにするイベント。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Notice {
    /// Internal と InternalHigh の置き場。
    #[save(1)]
    pub base: Va,
    /// 済めばシグナルになるイベント。
    #[save(2)]
    pub event: Option<ObjectId>,
    /// イベントのハンドルの下位のビットが立っていて、完了ポートに知らせない。
    #[save(3, absent = false)]
    pub silent: bool,
}

