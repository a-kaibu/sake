//! ハンドルの指すものの識別。表 ([`super::Handles`]) がこれを持ち、それぞれの中身の表は持ち主の crate にある。

use kome::{ObjectId, ProcessId};
use sake_save::Save;

/// 完了ポートの識別と、そのハンドルを待つ合図。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct PortKey {
    /// 作った順の番号 (使い回さない)。
    #[save(1)]
    number: u32,
    /// 知らせが残る間だけ立つ合図。
    #[save(2)]
    pub ready: ObjectId,
}

impl PortKey {
    /// 番号 `number`、合図 `ready` のポートの識別。
    #[must_use]
    pub const fn new(number: u32, ready: ObjectId) -> PortKey {
        PortKey { number, ready }
    }
}

/// 開いているファイルの識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct FileKey(u32);

impl FileKey {
    /// 番号 `number` のファイルの識別。
    #[must_use]
    pub const fn new(number: u32) -> FileKey {
        FileKey(number)
    }
}

/// 通知の識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct WatchKey(u32);

impl WatchKey {
    /// 番号 `number` の通知の識別。
    #[must_use]
    pub const fn new(number: u32) -> WatchKey {
        WatchKey(number)
    }
}

/// 作った子のプロセスのハンドルが指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ChildProcess {
    /// kome のプロセス。
    #[save(1)]
    pub process: ProcessId,
    /// プロセスの終了で数が 1 になる資源 (親のプロセスが保持する)。
    #[save(2)]
    pub exit: ObjectId,
}

/// 作った子のプロセスの最初のスレッドのハンドルが指すもの。スレッド ID はプロセス ID から決まる ([`crate::win::main_thread_id`])
/// ので持たない (ハンドルの表の枠に収める)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ChildThread {
    /// スレッドの属する kome のプロセス。
    #[save(1)]
    pub process: ProcessId,
    /// スレッドの終了で数が 1 になる資源 (親のプロセスが保持する)。
    #[save(2)]
    pub exit: ObjectId,
}

/// 変化の通知のハンドルが指すもの。名前を持てないので、ハンドルはいつも一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ChangeWatch {
    /// 変化の通知の表の鍵。
    #[save(1)]
    pub key: WatchKey,
    /// 待つ合図 (このハンドルの分を保持している)。
    #[save(2)]
    pub signal: ObjectId,
}

/// ハンドルが許す見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum SectionRights {
    /// 作ったハンドルか FILE_MAP_ALL_ACCESS で開いたハンドル: どの見え方も。
    #[save(1)]
    All,
    /// FILE_MAP_READ か FILE_MAP_COPY で開いたハンドル (kernel32 は FILE_MAP_COPY を FILE_MAP_READ で開く。
    /// guest/filemap2.golden の open.copy.view_read)。
    #[save(2)]
    Read,
    /// FILE_MAP_WRITE で開いたハンドル。
    #[save(3)]
    Write,
    /// FILE_MAP_READ | FILE_MAP_WRITE で開いたハンドル。
    #[save(4)]
    ReadWrite,
}
